# League run (Duos, fine Buy/Sell/Pass choices), 10000 games/generation, 3000 rating lobbies

Card-identity inputs: 1734 (3 blocks)

Override margins [buy, sell, pass]: [0.02, 0.05, 0.02] places

Generation 0 = ../data/league/duos_cards/gen4.json

## Generation 1
  self-play: 10000 games, 886273 samples, 1590s
  most chosen plans: Hold 26%; Schedule 19%; Hold+feed 8%; Hold+stronglast 5%; Hold+strongfirst 5%; Schedule+feed 4%;
  trained on 797645 samples in 26.0s: held-out MSE 0.0922 vs variance 0.1231 (R² 0.25)

```
bot                      teams     mean place   1st %     Elo  Elo@half
gen 1                     2417    1.881 ±0.043   52.5%    1589      1640
gen 0                     2398    2.354 ±0.040   22.4%    1530      1502
gen 0 coarse              2392    2.563 ±0.042   20.1%    1518      1513
slow 3-6-8-10-12          2386    2.785 ±0.042   15.3%    1461      1400
curve 2-5-7-9-11          2407    2.922 ±0.043   14.5%    1402      1445
```
  generation time 1777s

## Generation 2
  self-play: 10000 games, 845588 samples, 1642s
  most chosen plans: Schedule 31%; Hold 12%; Schedule+strongfirst 6%; Schedule+stronglast 6%; Schedule+feed 4%; Rush 3%;
  trained on 1558674 samples in 92.9s: held-out MSE 0.0971 vs variance 0.1276 (R² 0.24)

```
bot                      teams     mean place   1st %     Elo  Elo@half
gen 2                     2399    1.583 ±0.032   58.1%    1762      1658
gen 1                     2400    2.201 ±0.044   35.2%    1532      1603
gen 0 coarse              2395    2.699 ±0.040   13.2%    1417      1460
slow 3-6-8-10-12          2409    2.979 ±0.038    8.7%    1393      1409
curve 2-5-7-9-11          2397    3.037 ±0.040    9.8%    1396      1370
```
  generation time 1844s

## Generation 3
  self-play: 10000 games, 857791 samples, 683s
  most chosen plans: Schedule 33%; Hold 13%; Schedule+strongfirst 6%; Schedule+stronglast 5%; Schedule+feed 5%; Hold+feed 3%;
  trained on 1533041 samples in 39.0s: held-out MSE 0.0919 vs variance 0.1220 (R² 0.25)

```
bot                      teams     mean place   1st %     Elo  Elo@half
gen 2                     2411    1.682 ±0.033   51.5%    1663      1684
gen 3                     2415    1.730 ±0.034   49.9%    1693      1728
gen 0 coarse              2359    2.858 ±0.039    9.4%    1406      1404
slow 3-6-8-10-12          2437    3.066 ±0.036    6.4%    1388      1398
curve 2-5-7-9-11          2378    3.177 ±0.038    7.4%    1350      1286
```
  generation time 832s

## Generation 4
  self-play: 10000 games, 851976 samples, 670s
  most chosen plans: Schedule 33%; Hold 12%; Schedule+strongfirst 6%; Schedule+stronglast 5%; Schedule+feed 4%; Hold+norefresh 3%;
  trained on 1538790 samples in 55.9s: held-out MSE 0.0923 vs variance 0.1225 (R² 0.25)

```
bot                      teams     mean place   1st %     Elo  Elo@half
gen 4                     2373    1.698 ±0.036   54.0%    1685      1694
gen 3                     2413    1.789 ±0.035   46.5%    1665      1627
gen 0 coarse              2418    2.804 ±0.039   10.5%    1392      1465
slow 3-6-8-10-12          2419    3.040 ±0.037    6.9%    1393      1376
curve 2-5-7-9-11          2377    3.164 ±0.038    7.4%    1365      1339
```
  generation time 829s

## All generations together (6000 lobbies)

```
bot                      teams     mean place   1st %     Elo  Elo@half
gen 4                     4009    1.998 ±0.032   42.7%    1547      1631
gen 2                     3954    2.014 ±0.031   39.2%    1619      1598
gen 3                     3981    2.170 ±0.031   31.3%    1582      1600
gen 1                     3970    2.610 ±0.035   23.2%    1541      1448
gen 0                     4037    2.782 ±0.029    9.4%    1400      1439
curve 2-5-7-9-11          4049    3.407 ±0.026    4.7%    1311      1285
```
