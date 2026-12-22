# Boreen examples

These fixtures are small synthetic captures for four adapters: folded with ctags, speedscope, pprof, and JFR JSON. They use relative paths and invented `acme` names. They contain no real project symbols, host paths, or profiler binaries.

Run the commands from the repository root. Create the output directory first:

```sh
mkdir -p /tmp/boreen-examples
```

## Folded plus ctags

`folded-ctags/` has fifteen to thirty folded stack lines per side, explicit ctags JSON, and LCOV coverage. It needs explicit ctags files and runs without Universal Ctags on `PATH`.

```sh
boreen diff examples/folded-ctags/base.folded examples/folded-ctags/target.folded \
  --base-ctags examples/folded-ctags/base.ctags.json \
  --target-ctags examples/folded-ctags/target.ctags.json \
  --base-coverage examples/folded-ctags/base.info \
  --target-coverage examples/folded-ctags/target.info \
  --system-name acme \
  --json /tmp/boreen-examples/folded.json \
  --html /tmp/boreen-examples/folded.html
```

Expected signals:

- One material added edge from `OrderService::create_order` to `InventoryService::reserve_stock`.
- `OrdersRepository::save_order` keeps the same edges while its sample weight changes. It is absent from delta nodes because Boreen diffs edges by existence.
- Minor cross-component edges fall below the default 1% materiality threshold and fold into residual nodes.
- `OrderService::create_order` has partial target coverage and risk modifier 1.25.
- `test_create_order` is a hidden test delta by default. Pass `--show-tests` to include it.
- Flagless folded runs keep the legacy JSON inputs shape without format or ctags-used fields.

## Speedscope

`speedscope/` contains hand-written evented profiles with millisecond units, fractional timestamps, and file and line metadata on every frame. It runs without ctags.

```sh
boreen diff examples/speedscope/base.speedscope.json examples/speedscope/target.speedscope.json \
  --system-name acme \
  --json /tmp/boreen-examples/speedscope.json \
  --html /tmp/boreen-examples/speedscope.html
```

Expected signals:

- Format detection selects `speedscope` on both sides and records `ctags_used` false.
- The added edge to `reserve_stock` has target weight 7,500,000 nanoseconds.
- `charge_card` keeps the same edges while its active interval changes. It is absent from delta nodes.

## pprof

`pprof/` contains tiny committed gzip profiles with full function, file, and per-location line metadata, plus LCOV coverage. It runs without ctags or the Go pprof tool.

```sh
boreen diff examples/pprof/base.pprof examples/pprof/target.pprof \
  --base-coverage examples/pprof/base.info \
  --target-coverage examples/pprof/target.info \
  --system-name acme \
  --json /tmp/boreen-examples/pprof.json \
  --html /tmp/boreen-examples/pprof.html
```

Expected signals:

- Format detection selects `pprof` on both sides and records `ctags_used` false.
- The added edge to `reserve_stock` has target weight 700.
- `OrderService.create_order` maps to partial target coverage through its source file and location line, with risk modifier 1.25.

To regenerate the committed pprof fixtures, see [Regenerate example fixtures](../TESTING.md#regenerate-example-fixtures).

## JFR JSON

`jfr-json/` contains minimal `jdk.ExecutionSample` recordings with `com.acme.*` class names and no source file paths. It runs without ctags or a JVM recording.

```sh
boreen diff examples/jfr-json/base.jfr.json examples/jfr-json/target.jfr.json \
  --system-name acme \
  --json /tmp/boreen-examples/jfr.json \
  --html /tmp/boreen-examples/jfr.html
```

Expected signals:

- Format detection selects `jfr-json` on both sides and records `ctags_used` false.
- Scope-only frames resolve under root container `core`, with components from the last class segment such as `OrderService` and `InventoryService`.
- Qualified names keep the full `com.acme.*` scope prefix.
- The added edge from `com.acme.OrderService::createOrder` to `com.acme.InventoryService::reserveStock` has target weight 7.
- `chargeCard` keeps the same edges while its class weight changes. It is absent from delta nodes.
- Coverage is unknown without source paths or explicit ctags.
