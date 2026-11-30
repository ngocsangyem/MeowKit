//! Exercise audited skill scripts from each runtime's actual installation.
mod support;

use std::process::Command;

use mewkit_adapters::contract::{OwnershipIndex, Scope};
use mewkit_adapters::registry::emitted;
use mewkit_core::ownership::Origin;
use support::{install, kit, written};

#[test]
fn installed_scout_and_security_scanner_handle_project_paths() {
    if Command::new("python3").arg("--version").output().is_err()
        || Command::new("git").arg("--version").output().is_err()
    {
        eprintln!("skipped: python3 and git are required");
        return;
    }
    let kit = kit();
    for runtime in emitted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scope = Scope::project(root);
        let mut index = OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir);
        let plan = install(runtime, &kit, &scope, &mut index);
        let files = written(&plan);
        let script = |suffix: &str| {
            let matches: Vec<_> = files.keys().filter(|p| p.ends_with(suffix)).collect();
            assert_eq!(
                matches.len(),
                1,
                "{}: {suffix}: {matches:?}",
                runtime.name()
            );
            root.join(matches[0])
        };
        assert!(
            Command::new("git")
                .args(["init", "-q"])
                .current_dir(root)
                .status()
                .unwrap()
                .success()
        );
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/Credentials.ts"),
            "export const credential = 1;\n",
        )
        .unwrap();
        std::fs::write(root.join("src/login.ts"), "export const login: any = 1;\n").unwrap();
        let output = Command::new("python3")
            .arg(script("prompt-enhancer/scripts/scout-context.py"))
            .current_dir(root)
            .env_remove("MEOWKIT_AUTOBUILD_MODE")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(br#"{"keywords":["login","Credentials"]}"#)?;
                child.wait_with_output()
            })
            .unwrap();
        assert!(output.status.success(), "{}: scout failed", runtime.name());
        let text = String::from_utf8(output.stdout).unwrap();
        assert!(text.contains("src/login.ts"), "{}: {text}", runtime.name());
        assert!(
            !text.contains("Credentials.ts"),
            "{}: {text}",
            runtime.name()
        );
        let output = Command::new("python3")
            .arg(script("lint-and-validate/scripts/security-scan.py"))
            .arg(root.join("src"))
            .current_dir(root)
            .output()
            .unwrap();
        assert_eq!(
            output.status.code(),
            Some(1),
            "{}: {} {}",
            runtime.name(),
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("login.ts"),
            "{}",
            runtime.name()
        );
    }
}

#[test]
fn installed_stitch_scripts_reject_bad_quota_and_urls() {
    if Command::new("node").arg("--version").output().is_err() {
        eprintln!("skipped: node is required");
        return;
    }
    let kit = kit();
    for runtime in emitted() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let scope = Scope::project(root);
        let mut index = OwnershipIndex::new("0.0.0-test", "1", Origin::LocalDir);
        let plan = install(runtime, &kit, &scope, &mut index);
        let files = written(&plan);
        let script = |suffix: &str| {
            let matches: Vec<_> = files.keys().filter(|p| p.ends_with(suffix)).collect();
            assert_eq!(
                matches.len(),
                1,
                "{}: {suffix}: {matches:?}",
                runtime.name()
            );
            root.join(matches[0])
        };
        let output = Command::new("node")
            .arg(script("stitch/scripts/stitch-quota.ts"))
            .arg("check")
            .env("CLAUDE_PLUGIN_DATA", root.join("state"))
            .env("STITCH_QUOTA_LIMIT", "NaN")
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{} accepted an invalid limit",
            runtime.name()
        );
        assert!(!root.join("state/stitch/.stitch-quota.json").exists());
        let output = Command::new("node")
            .arg(script("stitch/scripts/stitch-write-output.ts"))
            .args([
                "--input",
                r#"{"screenId":"x","projectId":"x","imageUrl":"https://example.invalid/x"}"#,
            ])
            .current_dir(root)
            .output()
            .unwrap();
        assert!(
            !output.status.success(),
            "{} accepted an invalid URL",
            runtime.name()
        );
        assert!(!root.join("tasks/designs").exists());
    }
}
