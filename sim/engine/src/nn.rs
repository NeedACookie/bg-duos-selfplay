//! A small multilayer perceptron for the value network (M6), written out by hand so the
//! engine needs no ML framework: ReLU hidden layers, a sigmoid output, mean squared
//! error, Adam. Gradients of a minibatch are computed on several threads and summed.
//! Weights save to / load from JSON.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Dense {
    pub n_in: usize,
    pub n_out: usize,
    /// Row-major: w[o * n_in + i].
    pub w: Vec<f32>,
    pub b: Vec<f32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Mlp {
    pub layers: Vec<Dense>,
    /// Per-input normalisation (x - mean) / std, fitted on the training data.
    pub mean: Vec<f32>,
    pub std: Vec<f32>,
    /// Sparse inputs: an input vector may continue after its `mean.len()` dense values
    /// with indices (stored as f32) of active sparse inputs, each counting 1 (repeat an index
    /// to count it twice). They are the last `n_sparse` columns of the first layer and are
    /// not normalised. A network with `n_sparse == 0` ignores them.
    #[serde(default)]
    pub n_sparse: usize,
    /// What each sparse input stands for (checked by users against their own encoding).
    #[serde(default)]
    pub sparse_names: Vec<String>,
}

/// Training settings.
#[derive(Clone, Copy, Debug)]
pub struct Train {
    pub epochs: usize,
    pub batch: usize,
    pub lr: f32,
    pub l2: f32,
    pub threads: usize,
    pub seed: u64,
}

impl Default for Train {
    fn default() -> Self {
        Train { epochs: 8, batch: 256, lr: 1e-3, l2: 1e-5, threads: 8, seed: 1 }
    }
}

impl Mlp {
    /// Layer sizes, e.g. [n_features, 64, 64, 1]. He initialisation.
    pub fn new(sizes: &[usize], seed: u64) -> Self {
        let mut rng = Rng::new(seed);
        let mut layers = Vec::new();
        for w in sizes.windows(2) {
            let (n_in, n_out) = (w[0], w[1]);
            let scale = (2.0 / n_in as f32).sqrt();
            let w = (0..n_in * n_out).map(|_| gauss(&mut rng) * scale).collect();
            layers.push(Dense { n_in, n_out, w, b: vec![0.0; n_out] });
        }
        let n = sizes[0];
        Mlp { layers, mean: vec![0.0; n], std: vec![1.0; n], n_sparse: 0, sparse_names: Vec::new() }
    }

    /// This network with `names.len()` sparse inputs added (zero weights, so its
    /// predictions don't change until it is trained). Replaces any existing sparse inputs.
    pub fn with_sparse(&self, names: Vec<String>) -> Self {
        let mut m = self.clone();
        let nd = self.mean.len();
        let l = &mut m.layers[0];
        let n_in = nd + names.len();
        let mut w = vec![0f32; n_in * l.n_out];
        for o in 0..l.n_out {
            w[o * n_in..o * n_in + nd].copy_from_slice(&l.w[o * l.n_in..o * l.n_in + nd]);
        }
        l.w = w;
        l.n_in = n_in;
        m.n_sparse = names.len();
        m.sparse_names = names;
        m
    }

    /// This network with its sparse inputs matched to `names` by name: an input whose name
    /// it already had keeps its weights, a new name starts at zero, names it had that are
    /// no longer in `names` are dropped. Lets a trained network carry over to a new card
    /// set (a patch). Returns the network and (kept, added, dropped).
    pub fn remap_sparse(&self, names: &[String]) -> (Self, usize, usize, usize) {
        if self.n_sparse == 0 {
            return (self.with_sparse(names.to_vec()), 0, names.len(), 0);
        }
        let old: std::collections::HashMap<&str, usize> =
            self.sparse_names.iter().enumerate().map(|(i, n)| (n.as_str(), i)).collect();
        let mut m = self.with_sparse(names.to_vec());
        let nd = self.mean.len();
        let (l0, l) = (&self.layers[0], &mut m.layers[0]);
        let mut kept = 0;
        for (j, n) in names.iter().enumerate() {
            if let Some(&i) = old.get(n.as_str()) {
                kept += 1;
                for o in 0..l.n_out {
                    l.w[o * l.n_in + nd + j] = l0.w[o * l0.n_in + nd + i];
                }
            }
        }
        (m, kept, names.len() - kept, self.n_sparse - kept)
    }

    /// Dense layer sizes, e.g. [n_features, 64, 64, 1] (sparse inputs not counted).
    pub fn sizes(&self) -> Vec<usize> {
        let mut v = vec![self.mean.len()];
        v.extend(self.layers.iter().map(|l| l.n_out));
        v
    }

    /// Indices of the active sparse inputs in `x` (none if the network has no sparse inputs).
    #[inline]
    fn sparse<'x>(&self, x: &'x [f32]) -> &'x [f32] {
        if self.n_sparse == 0 { &[] } else { &x[self.mean.len().min(x.len())..] }
    }

    pub fn n_in(&self) -> usize {
        self.layers[0].n_in
    }

    /// Prediction in (0, 1).
    pub fn predict(&self, x: &[f32]) -> f32 {
        let mut a: Vec<f32> = x.iter().zip(&self.mean).zip(&self.std).map(|((v, m), s)| (v - m) / s).collect();
        let last = self.layers.len() - 1;
        let (nd, sp) = (self.mean.len(), self.sparse(x));
        for (k, l) in self.layers.iter().enumerate() {
            let mut z = l.b.clone();
            for o in 0..l.n_out {
                let row = &l.w[o * l.n_in..(o + 1) * l.n_in];
                z[o] += dot(row, &a);
                if k == 0 {
                    for &j in sp {
                        z[o] += row[nd + j as usize];
                    }
                }
            }
            if k < last {
                for v in z.iter_mut() {
                    *v = v.max(0.0);
                }
            }
            a = z;
        }
        sigmoid(a[0])
    }

    /// Fit the input normalisation to `xs`.
    pub fn fit_norm(&mut self, xs: &[Vec<f32>]) {
        let n = self.mean.len();
        let mut mean = vec![0f64; n];
        let mut sq = vec![0f64; n];
        for x in xs {
            for i in 0..n {
                mean[i] += x[i] as f64;
                sq[i] += (x[i] as f64).powi(2);
            }
        }
        let c = xs.len().max(1) as f64;
        for i in 0..n {
            let m = mean[i] / c;
            let var = (sq[i] / c - m * m).max(0.0);
            self.mean[i] = m as f32;
            self.std[i] = (var.sqrt() as f32).max(1e-3);
        }
    }

    /// Mean squared error over a data set.
    pub fn mse(&self, xs: &[Vec<f32>], ys: &[f32]) -> f64 {
        let s: f64 = xs.iter().zip(ys).map(|(x, &y)| ((self.predict(x) - y) as f64).powi(2)).sum();
        s / xs.len().max(1) as f64
    }

    /// Minibatch Adam on (xs, ys). Returns the training MSE after each epoch.
    pub fn train(&mut self, xs: &[Vec<f32>], ys: &[f32], t: Train) -> Vec<f64> {
        let mut rng = Rng::new(t.seed);
        let mut idx: Vec<usize> = (0..xs.len()).collect();
        let sizes: Vec<usize> = self.layers.iter().map(|l| l.w.len() + l.b.len()).collect();
        let total: usize = sizes.iter().sum();
        let (mut m1, mut m2) = (vec![0f32; total], vec![0f32; total]);
        let (b1, b2, eps) = (0.9f32, 0.999f32, 1e-8f32);
        let mut step = 0i32;
        let mut hist = Vec::new();
        for _ in 0..t.epochs {
            rng.shuffle(&mut idx);
            for chunk in idx.chunks(t.batch) {
                let g = self.batch_grad(xs, ys, chunk, t.threads);
                step += 1;
                let (c1, c2) = (1.0 - b1.powi(step), 1.0 - b2.powi(step));
                let mut k = 0;
                for l in self.layers.iter_mut() {
                    for p in l.w.iter_mut().chain(l.b.iter_mut()) {
                        let gr = g[k] / chunk.len() as f32 + t.l2 * *p;
                        m1[k] = b1 * m1[k] + (1.0 - b1) * gr;
                        m2[k] = b2 * m2[k] + (1.0 - b2) * gr * gr;
                        *p -= t.lr * (m1[k] / c1) / ((m2[k] / c2).sqrt() + eps);
                        k += 1;
                    }
                }
            }
            hist.push(self.mse(xs, ys));
        }
        hist
    }

    /// Summed gradient of 0.5·(pred − y)² over the batch (flat: per layer w then b).
    fn batch_grad(&self, xs: &[Vec<f32>], ys: &[f32], batch: &[usize], threads: usize) -> Vec<f32> {
        let total: usize = self.layers.iter().map(|l| l.w.len() + l.b.len()).sum();
        let threads = threads.clamp(1, batch.len().max(1));
        if threads == 1 || batch.len() < 64 {
            let mut g = vec![0f32; total];
            for &i in batch {
                self.backprop(&xs[i], ys[i], &mut g);
            }
            return g;
        }
        let per = batch.len().div_ceil(threads);
        let parts: Vec<Vec<f32>> = std::thread::scope(|sc| {
            let hs: Vec<_> = batch.chunks(per).map(|part| {
                sc.spawn(move || {
                    let mut g = vec![0f32; total];
                    for &i in part {
                        self.backprop(&xs[i], ys[i], &mut g);
                    }
                    g
                })
            }).collect();
            hs.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let mut g = vec![0f32; total];
        for p in parts {
            for (a, b) in g.iter_mut().zip(p) {
                *a += b;
            }
        }
        g
    }

    fn backprop(&self, x: &[f32], y: f32, g: &mut [f32]) {
        self.backprop_with(x, |p| p - y, g)
    }

    /// Minibatch Adam on groups of samples. A group holds alternatives from one position
    /// (e.g. the end states of different turns); the loss of a group is
    ///   Σ_k ½(p_k − y_k)²  +  w_diff · Σ_k ½((p_k − p̄) − (y_k − ȳ))²
    /// so besides the values the network is fitted to the differences within the group,
    /// which paired targets measure much more precisely than the values themselves. A group
    /// of one is an ordinary sample. `batch` counts groups. Returns the training MSE (of the
    /// values) after each epoch.
    pub fn train_groups(&mut self, xs: &[Vec<f32>], ys: &[f32], groups: &[Vec<usize>], w_diff: f32, t: Train) -> Vec<f64> {
        let mut rng = Rng::new(t.seed);
        let mut idx: Vec<usize> = (0..groups.len()).collect();
        let total: usize = self.layers.iter().map(|l| l.w.len() + l.b.len()).sum();
        let (mut m1, mut m2) = (vec![0f32; total], vec![0f32; total]);
        let (b1, b2, eps) = (0.9f32, 0.999f32, 1e-8f32);
        let mut step = 0i32;
        let mut hist = Vec::new();
        for _ in 0..t.epochs {
            rng.shuffle(&mut idx);
            for chunk in idx.chunks(t.batch) {
                let per = chunk.len().div_ceil(t.threads.max(1)).max(1);
                let me = &*self;
                let parts: Vec<(Vec<f32>, usize)> = std::thread::scope(|sc| {
                    let hs: Vec<_> = chunk.chunks(per).map(|part| sc.spawn(move || {
                        let mut g = vec![0f32; total];
                        let mut n = 0;
                        for &gi in part {
                            let grp = &groups[gi];
                            let r: Vec<f32> = grp.iter().map(|&i| me.predict(&xs[i]) - ys[i]).collect();
                            let rm = r.iter().sum::<f32>() / r.len() as f32;
                            for (k, &i) in grp.iter().enumerate() {
                                let d = r[k] + w_diff * (r[k] - rm);
                                me.backprop_with(&xs[i], |_| d, &mut g);
                            }
                            n += grp.len();
                        }
                        (g, n)
                    })).collect();
                    hs.into_iter().map(|h| h.join().unwrap()).collect()
                });
                let mut g = vec![0f32; total];
                let mut n = 0;
                for (p, c) in parts {
                    n += c;
                    for (a, b) in g.iter_mut().zip(p) {
                        *a += b;
                    }
                }
                step += 1;
                let (c1, c2) = (1.0 - b1.powi(step), 1.0 - b2.powi(step));
                let mut k = 0;
                for l in self.layers.iter_mut() {
                    for p in l.w.iter_mut().chain(l.b.iter_mut()) {
                        let gr = g[k] / n.max(1) as f32 + t.l2 * *p;
                        m1[k] = b1 * m1[k] + (1.0 - b1) * gr;
                        m2[k] = b2 * m2[k] + (1.0 - b2) * gr * gr;
                        *p -= t.lr * (m1[k] / c1) / ((m2[k] / c2).sqrt() + eps);
                        k += 1;
                    }
                }
            }
            hist.push(self.mse(xs, ys));
        }
        hist
    }

    /// Backpropagate a loss whose derivative by the prediction p is `dl(p)`.
    fn backprop_with(&self, x: &[f32], dl: impl Fn(f32) -> f32, g: &mut [f32]) {
        // forward, keeping activations
        let x0: Vec<f32> = x.iter().zip(&self.mean).zip(&self.std).map(|((v, m), s)| (v - m) / s).collect();
        let mut acts = vec![x0];
        let last = self.layers.len() - 1;
        let (nd, sp) = (self.mean.len(), self.sparse(x));
        for (k, l) in self.layers.iter().enumerate() {
            let a = acts.last().unwrap();
            let mut z = l.b.clone();
            for o in 0..l.n_out {
                let row = &l.w[o * l.n_in..(o + 1) * l.n_in];
                z[o] += dot(row, a);
                if k == 0 {
                    for &j in sp {
                        z[o] += row[nd + j as usize];
                    }
                }
            }
            if k < last {
                for v in z.iter_mut() {
                    *v = v.max(0.0);
                }
            }
            acts.push(z);
        }
        let p = sigmoid(acts[last + 1][0]);
        // dL/dz = dL/dp · p (1 - p)
        let mut delta = vec![dl(p) * p * (1.0 - p)];
        // offsets of each layer in g
        let mut offs = Vec::new();
        let mut o = 0;
        for l in &self.layers {
            offs.push(o);
            o += l.w.len() + l.b.len();
        }
        for k in (0..self.layers.len()).rev() {
            let l = &self.layers[k];
            let a_in = &acts[k];
            let off = offs[k];
            for out in 0..l.n_out {
                let d = delta[out];
                if d == 0.0 {
                    continue;
                }
                let row = &mut g[off + out * l.n_in..off + (out + 1) * l.n_in];
                for (gw, &ai) in row.iter_mut().zip(a_in) {
                    *gw += d * ai;
                }
                if k == 0 {
                    for &j in sp {
                        row[nd + j as usize] += d;
                    }
                }
                g[off + l.w.len() + out] += d;
            }
            if k > 0 {
                let mut nd = vec![0f32; l.n_in];
                for out in 0..l.n_out {
                    let d = delta[out];
                    if d == 0.0 {
                        continue;
                    }
                    for (n, &w) in nd.iter_mut().zip(&l.w[out * l.n_in..(out + 1) * l.n_in]) {
                        *n += d * w;
                    }
                }
                // ReLU of the layer below
                for (n, &a) in nd.iter_mut().zip(a_in) {
                    if a <= 0.0 {
                        *n = 0.0;
                    }
                }
                delta = nd;
            }
        }
    }

    pub fn save(&self, path: &std::path::Path) -> std::io::Result<()> {
        std::fs::write(path, serde_json::to_string(self).map_err(std::io::Error::other)?)
    }

    pub fn load(path: &std::path::Path) -> std::io::Result<Self> {
        serde_json::from_str(&std::fs::read_to_string(path)?).map_err(std::io::Error::other)
    }
}

#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[inline]
fn sigmoid(z: f32) -> f32 {
    1.0 / (1.0 + (-z).exp())
}

fn gauss(rng: &mut Rng) -> f32 {
    // Box–Muller
    let u1 = (rng.below(1 << 24) as f32 + 1.0) / (1u32 << 24) as f32;
    let u2 = rng.below(1 << 24) as f32 / (1u32 << 24) as f32;
    (-2.0 * u1.ln()).sqrt() * (2.0 * std::f32::consts::PI * u2).cos()
}
