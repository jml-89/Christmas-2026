use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Debug, Clone)]
struct ToyManifest {
    slug: String,
    crate_name: String,
    title: String,
    tagline: String,
    badge: String,
    accent: String,
    controls_hint: String,
    order: u32,
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("build-site") => match build_site(&args[1..]) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("Usage:");
            eprintln!("  cargo xtask build-site [--debug] [--out <dir>]");
            ExitCode::FAILURE
        }
    }
}

fn build_site(args: &[String]) -> Result<(), String> {
    let mut release = true;
    let mut out_dir = PathBuf::from("dist");

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--debug" => release = false,
            "--out" => {
                i += 1;
                let dir = args
                    .get(i)
                    .ok_or_else(|| "--out requires a directory path".to_string())?;
                out_dir = PathBuf::from(dir);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        i += 1;
    }

    let root = workspace_root()?;
    let out_path = if out_dir.is_absolute() {
        out_dir
    } else {
        root.join(out_dir)
    };

    let toys = discover_toys(&root.join("toys"))?;
    if toys.is_empty() {
        return Err("no toys found under toys/*/toy.toml".to_string());
    }

    println!("Discovered {} toy(s):", toys.len());
    for toy in &toys {
        println!("  - {} ({})", toy.title, toy.slug);
    }

    if out_path.exists() {
        fs::remove_dir_all(&out_path).map_err(|e| format!("failed to clean {}: {e}", out_path.display()))?;
    }
    fs::create_dir_all(&out_path).map_err(|e| format!("failed to create {}: {e}", out_path.display()))?;

    // Copy shared static assets
    let site_dir = root.join("site");
    for asset in ["style.css", "manifest.webmanifest", "icon.svg"] {
        fs::copy(site_dir.join(asset), out_path.join(asset))
            .map_err(|e| format!("failed to copy site/{asset}: {e}"))?;
    }

    // Add .nojekyll so GitHub Pages serves everything cleanly
    fs::write(out_path.join(".nojekyll"), "").map_err(|e| format!("failed to write .nojekyll: {e}"))?;

    let wasm_bindgen = find_wasm_bindgen()?;
    let toy_template =
        fs::read_to_string(site_dir.join("toy.html")).map_err(|e| format!("failed to read site/toy.html: {e}"))?;
    let hub_template =
        fs::read_to_string(site_dir.join("hub.html")).map_err(|e| format!("failed to read site/hub.html: {e}"))?;

    let mut cards_html = String::new();
    for toy in &toys {
        build_toy_wasm(&root, &wasm_bindgen, toy, release, &out_path)?;

        let module_stem = toy.crate_name.replace('-', "_");
        let toy_html = toy_template
            .replace("{{TITLE}}", &escape_html(&toy.title))
            .replace("{{TAGLINE}}", &escape_html(&toy.tagline))
            .replace("{{ACCENT}}", &escape_html(&toy.accent))
            .replace("{{CONTROLS_HINT}}", &escape_html(&toy.controls_hint))
            .replace("{{MODULE_JS}}", &format!("./pkg/{module_stem}.js"));

        let toy_dir = out_path.join(&toy.slug);
        fs::write(toy_dir.join("index.html"), toy_html)
            .map_err(|e| format!("failed to write {}/index.html: {e}", toy_dir.display()))?;

        cards_html.push_str(&render_toy_card(toy));
    }

    let hub_html = hub_template.replace("{{TOY_CARDS}}", &cards_html);
    fs::write(out_path.join("index.html"), hub_html).map_err(|e| format!("failed to write dist/index.html: {e}"))?;

    println!("Site generated at {}", out_path.display());
    Ok(())
}

fn build_toy_wasm(
    root: &Path,
    wasm_bindgen: &Path,
    toy: &ToyManifest,
    release: bool,
    out_path: &Path,
) -> Result<(), String> {
    println!(
        "Building {} ({})...",
        toy.crate_name,
        if release { "release" } else { "debug" }
    );

    let mut cargo_cmd = Command::new("cargo");
    cargo_cmd
        .current_dir(root)
        .arg("build")
        .arg("-p")
        .arg(&toy.crate_name)
        .arg("--target")
        .arg("wasm32-unknown-unknown");
    if release {
        cargo_cmd.arg("--release");
    }

    let status = cargo_cmd
        .status()
        .map_err(|e| format!("failed to invoke cargo build: {e}"))?;
    if !status.success() {
        return Err(format!("cargo build failed for {}", toy.crate_name));
    }

    let profile_dir = if release { "release" } else { "debug" };
    let wasm_name = format!("{}.wasm", toy.crate_name.replace('-', "_"));
    let wasm_path = target_dir(root, env::var_os("CARGO_TARGET_DIR"))
        .join("wasm32-unknown-unknown")
        .join(profile_dir)
        .join(&wasm_name);

    if !wasm_path.exists() {
        return Err(format!("expected wasm binary at {}", wasm_path.display()));
    }

    let pkg_dir = out_path.join(&toy.slug).join("pkg");
    fs::create_dir_all(&pkg_dir).map_err(|e| format!("failed to create {}: {e}", pkg_dir.display()))?;

    let status = Command::new(wasm_bindgen)
        .current_dir(root)
        .arg("--target")
        .arg("web")
        .arg("--no-typescript")
        .arg("--out-dir")
        .arg(&pkg_dir)
        .arg(&wasm_path)
        .status()
        .map_err(|e| format!("failed to run {}: {e}", wasm_bindgen.display()))?;
    if !status.success() {
        return Err(format!("wasm-bindgen failed for {}", toy.crate_name));
    }

    Ok(())
}

/// Where cargo puts its build output for this workspace: `CARGO_TARGET_DIR` when it is set
/// (relative paths are relative to the workspace root, where cargo is run), else `target/`.
fn target_dir(root: &Path, cargo_target_dir: Option<std::ffi::OsString>) -> PathBuf {
    match cargo_target_dir.filter(|dir| !dir.is_empty()) {
        Some(dir) => root.join(dir),
        None => root.join("target"),
    }
}

fn discover_toys(toys_dir: &Path) -> Result<Vec<ToyManifest>, String> {
    let entries = fs::read_dir(toys_dir).map_err(|e| format!("failed to read {}: {e}", toys_dir.display()))?;

    let mut toys = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|e| format!("failed to read entry: {e}"))?;
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let manifest_path = path.join("toy.toml");
        if !manifest_path.exists() {
            continue;
        }
        let content = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("failed to read {}: {e}", manifest_path.display()))?;
        let dir_slug = path
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| format!("invalid toy directory name: {}", path.display()))?
            .to_string();
        toys.push(parse_toy_manifest(&content, &dir_slug)?);
    }

    toys.sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.title.cmp(&b.title)));
    Ok(toys)
}

fn parse_toy_manifest(content: &str, default_slug: &str) -> Result<ToyManifest, String> {
    let mut kv = HashMap::new();
    for (line_idx, raw_line) in content.lines().enumerate() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| format!("invalid toy.toml line {}: {raw_line}", line_idx + 1))?;
        let key = key.trim().to_string();
        let value =
            parse_toml_value(value).map_err(|e| format!("invalid toy.toml line {}: {e}: {raw_line}", line_idx + 1))?;
        kv.insert(key, value);
    }

    let slug = kv.get("slug").cloned().unwrap_or_else(|| default_slug.to_string());
    let crate_name = kv.get("crate").cloned().unwrap_or_else(|| slug.clone());
    let title = kv
        .get("title")
        .cloned()
        .ok_or_else(|| format!("toy.toml for '{slug}' missing required 'title'"))?;
    let tagline = kv
        .get("tagline")
        .cloned()
        .unwrap_or_else(|| "Interactive WebGL2 holiday toy.".to_string());
    let badge = kv.get("badge").cloned().unwrap_or_else(|| "WebGL2 • Rust".to_string());
    let accent = kv.get("accent").cloned().unwrap_or_else(|| "#e63946".to_string());
    let controls_hint = kv
        .get("controls_hint")
        .cloned()
        .unwrap_or_else(|| "Click or drag to play".to_string());
    let order = kv.get("order").and_then(|v| v.parse::<u32>().ok()).unwrap_or(100);

    Ok(ToyManifest {
        slug,
        crate_name,
        title,
        tagline,
        badge,
        accent,
        controls_hint,
        order,
    })
}

/// The value side of a `key = value` line: a basic (`"…"`, with escapes) or literal (`'…'`)
/// string, or a bare scalar, each optionally followed by a `#` comment.
fn parse_toml_value(raw: &str) -> Result<String, String> {
    let raw = raw.trim();
    let after_string = |rest: &str, value: String| {
        let rest = rest.trim();
        if rest.is_empty() || rest.starts_with('#') {
            Ok(value)
        } else {
            Err(format!("unexpected text after string: {rest}"))
        }
    };
    if let Some(body) = raw.strip_prefix('\'') {
        let (value, rest) = body.split_once('\'').ok_or("unterminated string")?;
        return after_string(rest, value.to_string());
    }
    let Some(body) = raw.strip_prefix('"') else {
        return Ok(raw.split('#').next().unwrap_or(raw).trim().to_string());
    };
    let mut value = String::new();
    let mut chars = body.char_indices();
    while let Some((i, ch)) = chars.next() {
        match ch {
            '"' => return after_string(&body[i + 1..], value),
            '\\' => match chars.next().map(|(_, c)| c) {
                Some('n') => value.push('\n'),
                Some('t') => value.push('\t'),
                Some(c @ ('"' | '\\')) => value.push(c),
                Some(u @ ('u' | 'U')) => {
                    let digits = if u == 'u' { 4 } else { 8 };
                    let hex: String = chars.by_ref().take(digits).map(|(_, c)| c).collect();
                    let code = u32::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == digits);
                    value.push(
                        code.and_then(char::from_u32)
                            .ok_or(format!("bad unicode escape \\{u}{hex}"))?,
                    );
                }
                other => {
                    return Err(format!(
                        "unsupported escape \\{}",
                        other.map(String::from).unwrap_or_default()
                    ));
                }
            },
            _ => value.push(ch),
        }
    }
    Err("unterminated string".to_string())
}

fn render_toy_card(toy: &ToyManifest) -> String {
    format!(
        r#"        <a class="toy-card" href="./{slug}/" style="--card-accent: {accent};">
          <div class="toy-card-top">
            <span class="toy-badge">{badge}</span>
            <span class="toy-arrow" aria-hidden="true">PLAY &rarr;</span>
          </div>
          <h2 class="toy-title">{title}</h2>
          <p class="toy-tagline">{tagline}</p>
          <div class="toy-meta">
            <span class="toy-controls">{controls}</span>
          </div>
        </a>
"#,
        slug = escape_html(&toy.slug),
        accent = escape_html(&toy.accent),
        badge = escape_html(&toy.badge),
        title = escape_html(&toy.title),
        tagline = escape_html(&toy.tagline),
        controls = escape_html(&toy.controls_hint),
    )
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "could not determine workspace root".to_string())
}

fn find_wasm_bindgen() -> Result<PathBuf, String> {
    if let Ok(explicit) = env::var("WASM_BINDGEN") {
        let path = PathBuf::from(explicit);
        if path.exists() {
            return Ok(path);
        }
    }

    if let Ok(path_var) = env::var("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join("wasm-bindgen");
            if candidate.exists() {
                return Ok(candidate);
            }
        }
    }

    if let Ok(home) = env::var("HOME") {
        let fallback = PathBuf::from(home).join(".cargo/bin/wasm-bindgen");
        if fallback.exists() {
            return Ok(fallback);
        }
    }

    Err("wasm-bindgen CLI not found on PATH or in ~/.cargo/bin. Install wasm-bindgen-cli 0.2.130.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn manifest(body: &str) -> ToyManifest {
        parse_toy_manifest(body, "dir-slug").expect("manifest parses")
    }

    #[test]
    fn plain_manifest_values_and_defaults() {
        let toy = manifest("title = \"Elf Bowling\"\naccent = \"#e63946\"\norder = 3\n");
        assert_eq!(toy.title, "Elf Bowling");
        assert_eq!(toy.accent, "#e63946");
        assert_eq!(toy.order, 3);
        assert_eq!(toy.slug, "dir-slug");
        assert_eq!(toy.crate_name, "dir-slug");
    }

    /// TOML basic strings may carry escaped quotes, including right before the closing quote.
    #[test]
    fn escaped_quotes_in_a_string_survive() {
        let toy = manifest(r#"title = "Santa's \"Night Off\"""#);
        assert_eq!(toy.title, r#"Santa's "Night Off""#);
        let toy = manifest(r#"title = "Back\\slash • \u2605""#);
        assert_eq!(toy.title, "Back\\slash • ★");
    }

    /// A `#` comment after a value is not part of the value; a `#` inside a string is.
    #[test]
    fn trailing_comments_are_not_part_of_the_value() {
        let toy = manifest("title = \"T\" # the name\naccent = \"#abc\" # pink\norder = 4 # fourth\n");
        assert_eq!(toy.title, "T");
        assert_eq!(toy.accent, "#abc");
        assert_eq!(toy.order, 4);
    }

    #[test]
    fn literal_strings_are_taken_verbatim() {
        let toy = manifest("title = 'C:\\toys \"x\"'\n");
        assert_eq!(toy.title, "C:\\toys \"x\"");
    }

    #[test]
    fn malformed_strings_are_errors() {
        assert!(parse_toy_manifest("title = \"unterminated\n", "s").is_err());
        assert!(parse_toy_manifest("title = \"a\" junk\n", "s").is_err());
    }

    /// Every manifest in the repo parses, and to exactly what its quoted text says.
    #[test]
    fn the_repo_manifests_parse() {
        let toys = discover_toys(&workspace_root().unwrap().join("toys")).expect("toys parse");
        assert!(!toys.is_empty());
        for toy in &toys {
            for text in [&toy.title, &toy.tagline, &toy.badge, &toy.accent, &toy.controls_hint] {
                assert!(!text.is_empty() && !text.contains(['"', '\\']), "{}: {text}", toy.slug);
            }
            assert!(toy.order < 100, "{}: order did not parse", toy.slug);
        }
    }

    #[test]
    fn target_dir_follows_cargo_target_dir() {
        let root = Path::new("/ws");
        assert_eq!(target_dir(root, None), Path::new("/ws/target"));
        assert_eq!(target_dir(root, Some("/tmp/shared".into())), Path::new("/tmp/shared"));
        assert_eq!(target_dir(root, Some("build".into())), Path::new("/ws/build"));
    }
}
