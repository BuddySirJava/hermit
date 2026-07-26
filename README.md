# hermit

Hermetic ELF package manager for Linux. Installs binaries and shared libraries into an isolated content-addressed store and patches `DT_RUNPATH` so the dynamic linker loads the exact dependency tree.

## Build

```bash
cargo build --release
```

Binary: `target/release/hermit`

## Quick demo (fixtures)

```bash
./fixtures/build.sh   # needs system gcc

DEMO=$(pwd)/.hermit-demo
mkdir -p "$DEMO/index"
# Point index source_dir entries at absolute fixture paths (see fixtures/packages.json)
python3 - <<PY
import json, pathlib
root = pathlib.Path("fixtures").resolve()
data = json.loads((root/"packages.json").read_text())
for p in data["packages"]:
    p["source_dir"] = str(root / pathlib.Path(p["source_dir"]).name)
pathlib.Path("$DEMO/index/packages.json").write_text(json.dumps(data, indent=2))
PY

cargo run -p hermit -- --home "$DEMO" install app --profile
cargo run -p hermit -- --home "$DEMO" tree app
cargo run -p hermit -- --home "$DEMO" search lib
cargo run -p hermit -- --home "$DEMO" info app
```

## Commands

| Command | Description |
|---|---|
| `hermit install <pkg[@ver]...>` | Resolve, install to store, patch RUNPATH |
| `hermit remove <pkg...>` | Remove if no dependents |
| `hermit update [pkg...]` | Reinstall newest satisfying versions |
| `hermit search <query>` | Search local index |
| `hermit info <pkg>` | Show metadata |
| `hermit tree <pkg>` | ASCII dependency tree |

Global: `--home <path>`, `--profile`, `HERMIT_HOME`.

## Workspace

- `crates/hermit-elf` — ELF inspect / RUNPATH patch (goblin + elb)
- `crates/hermit-core` — graph, SemVer resolve, store, DB, tree, profiling
- `crates/hermit` — CLI
