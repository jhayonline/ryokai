use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use anyhow::{Context, Result, bail};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use serde::Deserialize;
use sha2::{Digest, Sha256};

mod browser_check;

#[derive(Deserialize)]
struct ToolManifest {
    bun: BunTool,
    tailwind: TailwindTool,
    three: ThreeTool,
    land_mask: HashedAsset,
}

#[derive(Deserialize)]
struct BunTool {
    version: String,
    sha256: String,
}

#[derive(Deserialize)]
struct TailwindTool {
    version: String,
    source_sha256: String,
    cli_sha256: String,
    output_sha256: String,
}

#[derive(Deserialize)]
struct ThreeTool {
    version: String,
    module_sha256: String,
    core_sha256: String,
    output_sha256: String,
}

#[derive(Deserialize)]
struct HashedAsset {
    sha256: String,
}

#[derive(Deserialize)]
struct FontAsset {
    file: String,
    sha256: String,
}

fn main() -> Result<()> {
    let arguments = env::args().skip(1).collect::<Vec<_>>();
    let repo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    match arguments.as_slice() {
        [command] if command == "assets" => sync_assets(&repo),
        [command, action] if command == "assets" && action == "sync" => sync_assets(&repo),
        [command] if command == "css" => build_css(&repo),
        [command, action] if command == "css" && action == "build" => build_css(&repo),
        [command] if command == "verify-source-policy" => verify_source_policy(&repo),
        [command] if command == "browser-check" => browser_check::run(&repo),
        _ => bail!(
            "usage: cargo run -p ryokai-ui-xtask -- <assets sync|css build|verify-source-policy|browser-check>"
        ),
    }
}

fn build_css(repo: &Path) -> Result<()> {
    let manifest = load_tool_manifest(repo)?;
    let bun = verify_bun(&manifest.bun)?;
    let generated = repo.join("target/ryokai-ui");
    let output = repo.join("target/site/pkg/ryokai-web-ui.css");
    fs::create_dir_all(&generated)?;
    fs::create_dir_all(output.parent().context("CSS output has no parent")?)?;

    let source = repo.join("apps/web-rs/src");
    let tailwind = repo.join("apps/web/node_modules/tailwindcss/index.css");
    verify_hash(&tailwind, &manifest.tailwind.source_sha256)?;
    let input = ryokai_web_ui::style::tailwind_input()
        .replace("apps/web-rs/src", source.to_string_lossy().as_ref())
        .replace(
            "@import \"tailwindcss\" source(none);",
            &format!("@import \"{}\" source(none);", tailwind.to_string_lossy()),
        );
    let input_path = generated.join("input.css");
    fs::write(&input_path, input)?;
    let bun_tmp = repo.join("target/bun-tmp");
    let bun_install = repo.join("target/bun-install");
    fs::create_dir_all(&bun_tmp)?;
    fs::create_dir_all(&bun_install)?;

    let cli = repo.join(format!(
        "target/bun-install/install/cache/@tailwindcss/cli@{}@@@1/dist/index.mjs",
        manifest.tailwind.version
    ));
    verify_hash(&cli, &manifest.tailwind.cli_sha256).with_context(|| {
        format!(
            "the pinned Tailwind CLI is not cached; seed @tailwindcss/cli@{} once before using the offline build",
            manifest.tailwind.version
        )
    })?;
    let status = Command::new(&bun)
        .current_dir(repo)
        .env("BUN_TMPDIR", &bun_tmp)
        .env("BUN_INSTALL", &bun_install)
        .arg("x")
        .args(["--bun", "--no-install"])
        .arg(format!("@tailwindcss/cli@{}", manifest.tailwind.version))
        .arg("-i")
        .arg(&input_path)
        .arg("-o")
        .arg(&output)
        .arg("--minify")
        .status()
        .context("run Tailwind CSS 4.3.3")?;
    if !status.success() {
        bail!("Tailwind CSS exited with {status}");
    }
    verify_hash(&output, &manifest.tailwind.output_sha256)?;
    println!("generated {}", output.display());
    Ok(())
}

fn sync_assets(repo: &Path) -> Result<()> {
    let manifest = load_tool_manifest(repo)?;
    let bun = verify_bun(&manifest.bun)?;
    verify_font_assets(repo)?;
    let source = fs::read_to_string(repo.join("apps/web/src/components/landing/land-mask.ts"))?;
    let marker = "export const LAND_MASK_BASE64 =\n  \"";
    let encoded = source
        .split_once(marker)
        .context("land-mask marker is missing")?
        .1
        .split_once("\";")
        .context("land-mask terminator is missing")?
        .0;
    let mask = STANDARD
        .decode(encoded)
        .context("land mask is not valid base64")?;
    verify_bytes("decoded land mask", &mask, &manifest.land_mask.sha256)?;

    // These belong in Cargo Leptos' public input, not its generated site output.
    // `cargo leptos watch` replaces target/site on every rebuild.
    let public_assets = repo.join("apps/web-rs/public/assets");
    let public_vendor = repo.join("apps/web-rs/public/vendor");
    fs::create_dir_all(&public_assets)?;
    fs::create_dir_all(&public_vendor)?;
    fs::write(public_assets.join("land-mask.bin"), mask)?;

    let three_root = repo.join("apps/web/node_modules/three");
    let package = fs::read_to_string(three_root.join("package.json"))?;
    if !package.contains(&format!("\"version\": \"{}\"", manifest.three.version)) {
        bail!(
            "Three.js package is not pinned to {}",
            manifest.three.version
        );
    }
    let three = three_root.join("build/three.module.js");
    let three_core = repo.join("apps/web/node_modules/three/build/three.core.js");
    verify_hash(&three, &manifest.three.module_sha256)?;
    verify_hash(&three_core, &manifest.three.core_sha256)?;

    let generated = repo.join("target/ryokai-ui");
    fs::create_dir_all(&generated)?;
    let entry = generated.join("three-entry.js");
    fs::write(
        &entry,
        format!(
            "export {{WebGLRenderer,Scene,PerspectiveCamera,Group,Mesh,SphereGeometry,ShaderMaterial,Color,Vector3,BufferGeometry,Float32BufferAttribute,Points,QuadraticBezierCurve3,TubeGeometry}} from '{}';\n",
            three.to_string_lossy()
        ),
    )?;
    // Keep the generated browser bundle as data so GitHub Linguist continues to
    // report this UI as Rust. The Axum route gives it the JavaScript MIME type.
    let output = public_vendor.join("three.module.bin");
    let status = Command::new(&bun)
        .current_dir(repo)
        .args(["build"])
        .arg(&entry)
        .args(["--target=browser", "--format=esm", "--minify", "--outfile"])
        .arg(&output)
        .status()
        .context("tree-shake and minify pinned Three.js")?;
    if !status.success() {
        bail!("Three.js bundle exited with {status}");
    }
    verify_hash(&output, &manifest.three.output_sha256)?;
    println!(
        "synced land mask and pinned Three.js {} into apps/web-rs/public",
        manifest.three.version
    );
    Ok(())
}

fn verify_font_assets(repo: &Path) -> Result<()> {
    let manifest_path = repo.join("apps/web-rs/assets/font-manifest.toml");
    let manifest: BTreeMap<String, FontAsset> =
        toml::from_str(&fs::read_to_string(&manifest_path)?)
            .with_context(|| format!("parse {}", manifest_path.display()))?;
    for asset in manifest.values() {
        verify_hash(&repo.join("apps/web-rs").join(&asset.file), &asset.sha256)?;
    }
    Ok(())
}

fn load_tool_manifest(repo: &Path) -> Result<ToolManifest> {
    let path = repo.join("apps/web-rs/assets/tool-manifest.toml");
    toml::from_str(&fs::read_to_string(&path)?).with_context(|| format!("parse {}", path.display()))
}

fn verify_bun(expected: &BunTool) -> Result<PathBuf> {
    let path = env::var_os("PATH")
        .and_then(|path| {
            env::split_paths(&path)
                .map(|directory| directory.join("bun"))
                .find(|candidate| candidate.is_file())
        })
        .context("Bun is required but was not found on PATH")?;
    verify_hash(&path, &expected.sha256)?;
    let output = Command::new(&path).arg("--version").output()?;
    let actual = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.status.success() || actual != expected.version {
        bail!(
            "Bun version mismatch: expected {}, got {actual}",
            expected.version
        );
    }
    Ok(path)
}

fn verify_hash(path: &Path, expected: &str) -> Result<()> {
    let bytes = fs::read(path).with_context(|| format!("read {}", path.display()))?;
    verify_bytes(path.to_string_lossy().as_ref(), &bytes, expected)
}

fn verify_bytes(label: &str, bytes: &[u8], expected: &str) -> Result<()> {
    let actual = format!("{:x}", Sha256::digest(bytes));
    if actual != expected {
        bail!("integrity check failed for {label}: expected {expected}, got {actual}");
    }
    Ok(())
}

fn verify_source_policy(repo: &Path) -> Result<()> {
    let roots = [repo.join("apps/web-rs"), repo.join("tools/ui-xtask")];
    let mut offenders = Vec::new();
    for root in roots {
        collect_forbidden(&root, &mut offenders)?;
    }
    if !offenders.is_empty() {
        offenders.sort();
        bail!(
            "authored browser source is forbidden:\n{}",
            offenders.join("\n")
        );
    }
    println!("source policy passed: Rust-owned source contains no authored CSS or JavaScript");
    Ok(())
}

fn collect_forbidden(path: &Path, offenders: &mut Vec<String>) -> Result<()> {
    const FORBIDDEN: [&str; 6] = ["css", "js", "jsx", "ts", "tsx", "mjs"];
    for entry in fs::read_dir(path).with_context(|| format!("scan {}", path.display()))? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_forbidden(&path, offenders)?;
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| FORBIDDEN.contains(&extension))
        {
            offenders.push(path.display().to_string());
        }
    }
    Ok(())
}
