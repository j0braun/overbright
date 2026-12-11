# Run compare, checked on the real game

`run-compare-checked.png`: Studio's Bench, Run compare, after "Check at every frame rate" on two runs the game
recorded itself (a straight drive and a weaving one, 1440 ticks each, on a career sprint's track). The line under
"What changed in play" reads "the comparison is identical at 30, 60, 120, 200 fps".

Made with the test `studio::bench::game_tests::two_runs_the_real_game_recorded_compare_identically_at_every_frame_rate`
(needs the game files and the built game program) run with `OB_BENCH_FIXTURE_OUT=<folder>`, which keeps the mod and its
two runs, and then

```
overbright-studio --shot run-compare-checked.png --size 1600x900 --maps <folder>/maps --mod bench-runs \
  --workspace bench --bench-view runs --bench-go prove
```
