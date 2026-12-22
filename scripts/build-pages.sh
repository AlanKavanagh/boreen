#!/bin/sh
set -eu

fail() {
  printf 'build-pages: error: %s\n' "$*" >&2
  exit 1
}

main() {
  [ "$#" -ge 1 ] || fail "usage: $0 <output-dir> [path-to-boreen]"

  script_dir=$(unset CDPATH; cd -- "$(dirname -- "$0")" && pwd)
  repo_root=$(unset CDPATH; cd -- "$script_dir/.." && pwd)
  site_arg=$1
  boreen_bin=${2:-target/release/boreen}

  case "$site_arg" in
    "") fail "output directory must not be empty" ;;
    /*) site_abs=$site_arg ;;
    *) site_abs="$repo_root/$site_arg" ;;
  esac

  case "$site_abs" in
    "/"|"$repo_root"|"$repo_root/") fail "refusing unsafe output directory '$site_arg'" ;;
  esac

  case "/$site_abs/" in
    */../*) fail "output directory must not contain '..'" ;;
  esac

  case "$site_abs" in
    "$repo_root"/*)
      site_rel=${site_abs#"$repo_root"/}
      site_rel=${site_rel%/}
      case "$site_rel" in
        _site|_site/*) ;;
        *) fail "output directory inside the repository must be under _site/" ;;
      esac
      ;;
  esac

  case "$boreen_bin" in
    /*) ;;
    *) boreen_bin="$repo_root/$boreen_bin" ;;
  esac
  [ -x "$boreen_bin" ] || fail "boreen binary is not executable: $boreen_bin"

  if [ -e "$site_abs" ] && [ ! -d "$site_abs" ]; then
    fail "output path exists and is not a directory: $site_abs"
  fi

  mkdir -p "$site_abs/assets"
  rm -f "$site_abs/index.html" \
    "$site_abs/folded.html" \
    "$site_abs/speedscope.html" \
    "$site_abs/pprof.html" \
    "$site_abs/jfr.html" \
    "$site_abs/assets/boreen-logo.jpg"

  cp "$repo_root/assets/boreen-logo.jpg" "$site_abs/assets/boreen-logo.jpg"

  cd "$repo_root"

  "$boreen_bin" diff examples/folded-ctags/base.folded examples/folded-ctags/target.folded \
    --base-ctags examples/folded-ctags/base.ctags.json \
    --target-ctags examples/folded-ctags/target.ctags.json \
    --base-coverage examples/folded-ctags/base.info \
    --target-coverage examples/folded-ctags/target.info \
    --system-name acme \
    --html "$site_abs/folded.html"

  "$boreen_bin" diff examples/speedscope/base.speedscope.json examples/speedscope/target.speedscope.json \
    --system-name acme \
    --html "$site_abs/speedscope.html"

  "$boreen_bin" diff examples/pprof/base.pprof examples/pprof/target.pprof \
    --base-coverage examples/pprof/base.info \
    --target-coverage examples/pprof/target.info \
    --system-name acme \
    --html "$site_abs/pprof.html"

  "$boreen_bin" diff examples/jfr-json/base.jfr.json examples/jfr-json/target.jfr.json \
    --system-name acme \
    --html "$site_abs/jfr.html"

  cat > "$site_abs/index.html" <<'EOF'
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Boreen examples</title>
<style>
  :root { color-scheme: dark; }
  body { margin: 0; font-family: system-ui, -apple-system, sans-serif; background: #1c1f24; color: #e6e8eb; line-height: 1.5; }
  main { max-width: 46rem; margin: 0 auto; padding: 3rem 1.5rem 4rem; }
  header { text-align: center; margin-bottom: 2.5rem; }
  header img { width: min(18rem, 70vw); height: auto; border-radius: 1rem; }
  h1 { margin: 1rem 0 0.5rem; font-size: 2rem; }
  p { margin: 0.75rem 0; color: #b8bec7; }
  ul { list-style: none; padding: 0; display: grid; gap: 0.75rem; }
  li a { display: block; padding: 1rem 1.25rem; border: 1px solid #3a4048; border-radius: 0.75rem; color: #e6e8eb; text-decoration: none; background: #24282f; }
  li a:hover, li a:focus { border-color: #6aa86a; background: #2a3038; }
  li strong { display: block; margin-bottom: 0.25rem; }
  li span { color: #b8bec7; font-size: 0.95rem; }
  footer { margin-top: 2.5rem; font-size: 0.9rem; color: #9aa2ad; }
  a { color: #9ed69e; }
</style>
</head>
<body>
<main>
  <header>
    <img src="assets/boreen-logo.jpg" alt="Boreen logo">
    <h1>Boreen example reports</h1>
    <p>Runtime-observed execution diffs generated from the synthetic fixtures in <a href="https://github.com/AlanKavanagh/boreen/blob/main/examples/README.md">examples/README.md</a>.</p>
  </header>
  <ul>
    <li><a href="folded.html"><strong>Folded plus ctags</strong><span>Explicit ctags resolution, partial coverage, residual folding, and a hidden test symbol.</span></a></li>
    <li><a href="speedscope.html"><strong>Speedscope</strong><span>File and line metadata without ctags, millisecond event timings, and an added edge.</span></a></li>
    <li><a href="pprof.html"><strong>pprof</strong><span>Gzip pprof metadata without ctags, LCOV coverage, and an added edge.</span></a></li>
    <li><a href="jfr.html"><strong>JFR JSON</strong><span>Scope-only hierarchy from JFR execution samples without source file paths.</span></a></li>
  </ul>
  <footer>
    <p>These pages are rebuilt from the example fixtures on every push to <code>main</code>.</p>
    <p><a href="https://github.com/AlanKavanagh/boreen">Boreen on GitHub</a></p>
  </footer>
</main>
</body>
</html>
EOF

  printf 'Built example site at %s\n' "$site_abs"
}

main "$@"
