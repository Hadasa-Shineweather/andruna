//! The farm's runs on GitHub (ADR 0059): `farm-plan`, which decides per
//! stage whether a farm run builds or reuses an earlier artifact with the
//! same key, and `fetch-guest`, which downloads the farm's outputs into the
//! checkout. Both use the GitHub CLI (`gh`).
//!
//! Only artifacts of runs whose head is this repository count (never a
//! pull request from a fork), so only people who can push here decide what
//! the farm serves.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::{Value, json};

use crate::farm::{self, Manifest, STAGES, Stage, Tree};
use crate::util::{self, Context, Error, Result};

fn gh() -> Command {
    let mut c = Command::new("gh");
    c.env("GH_PROMPT_DISABLED", "1");
    c
}

fn gh_api(path: &str, fields: &[(&str, &str)]) -> Result<Value> {
    let mut c = gh();
    c.args(["api", "-X", "GET", path]);
    for (k, v) in fields {
        c.arg("-f").arg(format!("{k}={v}"));
    }
    let out = util::output_raw(&mut c).map_err(|e| {
        Error::msg(format!(
            "{e}\n(fetch-guest needs the GitHub CLI, `gh`, signed in: `gh auth login`)"
        ))
    })?;
    serde_json::from_str(&out).map_err(|e| Error::msg(format!("gh api {path}: {e}")))
}

/// One artifact of a run of this repository.
#[derive(Clone, Debug)]
pub struct Found {
    pub run_id: u64,
    pub head_sha: String,
    pub head_branch: String,
    pub created_at: String,
}

fn found_list(v: &Value) -> Vec<Found> {
    let mut out = Vec::new();
    for a in v["artifacts"].as_array().into_iter().flatten() {
        let run = &a["workflow_run"];
        let same_repo = run["repository_id"].as_u64().is_some()
            && run["repository_id"] == run["head_repository_id"];
        if a["expired"].as_bool() != Some(false) || !same_repo {
            continue;
        }
        if let Some(run_id) = run["id"].as_u64() {
            out.push(Found {
                run_id,
                head_sha: run["head_sha"].as_str().unwrap_or("").into(),
                head_branch: run["head_branch"].as_str().unwrap_or("").into(),
                created_at: a["created_at"].as_str().unwrap_or("").into(),
            });
        }
    }
    // Newest first.
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at));
    out
}

/// Unexpired artifacts with exactly this name, newest first.
pub fn artifacts_named(name: &str) -> Result<Vec<Found>> {
    let v = gh_api(
        "repos/{owner}/{repo}/actions/artifacts",
        &[("name", name), ("per_page", "100")],
    )?;
    Ok(found_list(&v))
}

/// The newest run holding the outputs of a stage for a key.
pub fn find_key(stage: &str, arch: &str, key: &str) -> Result<Option<Found>> {
    Ok(artifacts_named(&farm::marker_name(stage, arch, key))?
        .into_iter()
        .next())
}

/// The names of the unexpired artifacts in an API answer.
fn artifact_names(v: &Value) -> Vec<String> {
    v["artifacts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|a| a["expired"].as_bool() == Some(false))
        .filter_map(|a| a["name"].as_str().map(String::from))
        .collect()
}

/// The names of a run's unexpired artifacts (a farm run has two per leg:
/// the outputs and the marker).
fn run_artifacts(run: u64) -> Result<Vec<String>> {
    let v = gh_api(
        &format!("repos/{{owner}}/{{repo}}/actions/runs/{run}/artifacts"),
        &[("per_page", "100")],
    )?;
    Ok(artifact_names(&v))
}

/// [`run_artifacts`], asked once per run.
fn run_artifacts_memo(memo: &mut BTreeMap<u64, Vec<String>>, run: u64) -> Result<&[String]> {
    if let std::collections::btree_map::Entry::Vacant(e) = memo.entry(run) {
        e.insert(run_artifacts(run)?);
    }
    Ok(&memo[&run])
}

// ---------------------------------------------------------------------------
// farm-plan

pub struct PlanOptions {
    pub stages: Vec<String>,
    pub arches: Vec<String>,
    pub reuse: bool,
    pub github_output: bool,
}

/// The (stage, arch) pairs to produce: the requested ones and everything
/// they are built from, in wave order.
pub fn closure(
    stages: &[String],
    arches: &[String],
) -> Result<Vec<(&'static Stage, &'static str)>> {
    let mut want: Vec<(&'static Stage, &'static str)> = Vec::new();
    let all = stages.iter().any(|s| s == "all");
    let names: Vec<&str> = if all || stages.is_empty() {
        STAGES.iter().map(|s| s.name).collect()
    } else {
        stages.iter().map(|s| s.as_str()).collect()
    };
    let mut stack = Vec::new();
    for n in names {
        let s = farm::stage(n)?;
        for a in arches {
            if a != "x64" && a != "arm64" {
                return Err(Error::msg(format!(
                    "unknown arch `{a}`; expected x64 or arm64"
                )));
            }
            stack.push((s, farm::stage_arch(s, a)));
        }
    }
    while let Some((s, a)) = stack.pop() {
        if want.iter().any(|(w, wa)| w.name == s.name && *wa == a) {
            continue;
        }
        want.push((s, a));
        stack.extend(farm::deps_of(s, a));
    }
    want.sort_by_key(|(s, a)| {
        (
            s.wave,
            STAGES.iter().position(|x| x.name == s.name),
            a.to_string(),
        )
    });
    Ok(want)
}

pub fn plan(o: &PlanOptions) -> Result<()> {
    let tree = Tree::at("HEAD")?;
    let mut memo = BTreeMap::new();
    let mut waves: BTreeMap<u8, Vec<Value>> = (0..=3).map(|w| (w, Vec::new())).collect();
    let mut summary = vec![
        format!("## Guest farm plan ({})", &tree.commit[..12]),
        String::new(),
        "| Stage | Arch | Key | Action |".to_string(),
        "| --- | --- | --- | --- |".to_string(),
    ];
    // Legs built from AOSP sources: the sources job runs only for them.
    let mut source_builds = 0;
    for (s, a) in closure(&o.stages, &o.arches)? {
        let key = farm::key(&tree, s, a, &mut memo)?;
        let reuse = if o.reuse {
            find_key(s.name, a, &key)?
        } else {
            None
        };
        if reuse.is_none() && !s.projects.is_empty() {
            source_builds += 1;
        }
        let runner = if reuse.is_some() {
            "ubuntu-latest"
        } else if s.name == "boot-image" && a == "arm64" {
            "windows-11-arm"
        } else {
            "windows-latest"
        };
        let deps: Vec<String> = farm::deps_of(s, a)
            .iter()
            .map(|(d, da)| format!("{}-{da}", d.name))
            .collect();
        let pattern = match deps.len() {
            0 => String::new(),
            1 => format!("guest-{}", deps[0]),
            _ => format!("guest-{{{}}}", deps.join(",")),
        };
        let action = match &reuse {
            Some(f) => format!(
                "reuse run {} ({})",
                f.run_id,
                &f.head_sha[..12.min(f.head_sha.len())]
            ),
            None => "build".into(),
        };
        println!("{:<14} {:<6} {} {action}", s.name, a, &key[..16]);
        summary.push(format!(
            "| {} | {a} | `{}` | {action} |",
            s.name,
            &key[..16]
        ));
        waves.get_mut(&s.wave).expect("waves 0..=3").push(json!({
            "stage": s.name,
            "arch": a,
            "key": key,
            "reuse": reuse.map(|f| f.run_id.to_string()).unwrap_or_default(),
            "runner": runner,
            "deps": pattern,
            "artifact": farm::artifact_name(s.name, a),
            "marker": farm::marker_name(s.name, a, &key),
        }));
    }
    if o.github_output {
        let mut text = String::new();
        for (w, legs) in &waves {
            text.push_str(&format!("wave{w}={}\n", json!({ "include": legs })));
            text.push_str(&format!("wave{w}_count={}\n", legs.len()));
        }
        text.push_str(&format!("source_builds={source_builds}\n"));
        append_env_file("GITHUB_OUTPUT", &text)?;
        append_env_file("GITHUB_STEP_SUMMARY", &(summary.join("\n") + "\n"))?;
    }
    Ok(())
}

fn append_env_file(var: &str, text: &str) -> Result<()> {
    let path = std::env::var_os(var)
        .ok_or_else(|| Error::msg(format!("{var} is not set (not in GitHub Actions)")))?;
    use std::io::Write as _;
    let mut f = fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(&path)?;
    f.write_all(text.as_bytes())?;
    Ok(())
}

// ---------------------------------------------------------------------------
// farm-summary

/// Prints a table of the manifests in a directory (the farm's markers) to
/// the step summary: what was built or reused, how long it took, sizes.
pub fn summary(dir: &Path) -> Result<()> {
    let mut files = Vec::new();
    for e in fs::read_dir(dir).context(|| format!("cannot read {}", dir.display()))? {
        let p = e?.path();
        if p.extension().is_some_and(|x| x == "json") {
            files.push(p);
        } else if p.is_dir() {
            for e in fs::read_dir(&p)? {
                let q = e?.path();
                if q.extension().is_some_and(|x| x == "json") {
                    files.push(q);
                }
            }
        }
    }
    let this_run = std::env::var("GITHUB_RUN_ID").unwrap_or_default();
    let mut rows = Vec::new();
    for f in files {
        let m: Manifest = serde_json::from_str(&fs::read_to_string(&f)?)
            .map_err(|e| Error::msg(format!("{}: {e}", f.display())))?;
        let how = if m.run_id == this_run {
            match m.build_seconds {
                Some(s) => format!("built in {}m{:02}s", s / 60, s % 60),
                None => "built".into(),
            }
        } else {
            format!(
                "reused from run {} ({})",
                m.run_id,
                &m.commit[..12.min(m.commit.len())]
            )
        };
        rows.push((
            STAGES.iter().position(|s| s.name == m.stage),
            m.arch.clone(),
            format!(
                "| {} | {} | {how} | {} | {:.1} MB |",
                m.stage,
                m.arch,
                m.files.len(),
                m.total_size as f64 / 1e6
            ),
        ));
    }
    rows.sort();
    let mut text = vec![
        "## Guest farm outputs".to_string(),
        String::new(),
        "| Stage | Arch | Result | Files | Size |".to_string(),
        "| --- | --- | --- | --- | --- |".to_string(),
    ];
    text.extend(rows.into_iter().map(|r| r.2));
    let text = text.join("\n") + "\n";
    print!("{text}");
    if std::env::var_os("GITHUB_STEP_SUMMARY").is_some() {
        append_env_file("GITHUB_STEP_SUMMARY", &text)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// fetch-guest

pub enum Source {
    /// The key of HEAD, else the key of the merge base with origin/main.
    Default,
    Run(u64),
    Branch(String),
    Commit(String),
}

pub struct FetchOptions {
    pub stages: Vec<String>,
    pub arch: String,
    pub source: Source,
    pub dry_run: bool,
}

struct Pick {
    stage: &'static Stage,
    arch: &'static str,
    run: u64,
    /// The key the outputs must have, when the pick was made by key.
    expected: Option<String>,
    /// For a pick made by run (`--run`, `--branch`, `--commit`): the run's
    /// marker for the stage, whose manifest gives the key before the
    /// outputs are downloaded.
    marker: Option<String>,
    what: String,
}

/// The pick of a stage from one run, given the names of the run's
/// artifacts; none when the run lacks the stage's outputs. The run's marker
/// for the stage (exactly one, its name ending in hex digits) goes with the
/// pick: at install its manifest gives the stage's full key, so a copy on
/// this machine with that key is used instead of a download.
fn pick_in_run(
    s: &'static Stage,
    a: &'static str,
    run: u64,
    names: &[String],
    what: String,
) -> Option<Pick> {
    let artifact = farm::artifact_name(s.name, a);
    if !names.contains(&artifact) {
        return None;
    }
    let prefix = farm::marker_name(s.name, a, "");
    let markers: Vec<&String> = names
        .iter()
        .filter(|n| {
            n.strip_prefix(&prefix)
                .is_some_and(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_hexdigit()))
        })
        .collect();
    Some(Pick {
        stage: s,
        arch: a,
        run,
        expected: None,
        marker: match markers.as_slice() {
            [m] => Some(m.to_string()),
            _ => None,
        },
        what,
    })
}

/// The newest run of a branch among artifacts found by name.
fn newest_on_branch(found: Vec<Found>, branch: &str) -> Option<Found> {
    found.into_iter().find(|f| f.head_branch == branch)
}

/// The full key in a stage's marker downloaded to `dir`: the marker holds
/// the manifest of the stage's outputs, whose key must start with the part
/// the marker's name carries.
fn marker_key(dir: &Path, stage: &str, arch: &str, marker: &str) -> Result<String> {
    let m = read_manifest(&dir.join(format!("{stage}-{arch}.json")))?;
    let named = marker
        .strip_prefix(&farm::marker_name(stage, arch, ""))
        .unwrap_or("");
    if m.format != farm::FORMAT
        || m.stage != stage
        || m.arch != arch
        || named.is_empty()
        || !m.key.starts_with(named)
    {
        return Err(Error::msg(format!(
            "{marker} holds the manifest of {} {} (format {}, key {})",
            m.stage, m.arch, m.format, m.key
        )));
    }
    Ok(m.key)
}

/// Downloads a run's marker (a few kilobytes) and reads the stage's key
/// from it.
fn key_of_marker(run: u64, stage: &str, arch: &str, marker: &str) -> Result<String> {
    let dir = util::repo_root()
        .join("out")
        .join(".farm-download")
        .join(format!("{stage}-{arch}.marker"));
    util::remove_dir_all_if_exists(&dir)?;
    fs::create_dir_all(&dir)?;
    let key = util::run(
        gh().args(["run", "download", &run.to_string(), "-n", marker])
            .arg("-D")
            .arg(&dir),
    )
    .and_then(|()| marker_key(&dir, stage, arch, marker));
    let _ = util::remove_dir_all_if_exists(&dir);
    key
}

fn git_out(args: &[&str]) -> Result<String> {
    util::output(
        Command::new("git")
            .arg("-C")
            .arg(util::repo_root())
            .args(args),
    )
}

pub fn fetch(o: &FetchOptions) -> Result<()> {
    let stages = if o.stages.is_empty() {
        vec!["art".to_string()]
    } else {
        o.stages.clone()
    };
    let legs = closure(&stages, std::slice::from_ref(&o.arch))?;
    // Keys of HEAD, for the default source and for warnings.
    let head = Tree::at("HEAD")?;
    let mut head_memo = BTreeMap::new();
    let mut base: Option<(Tree, BTreeMap<String, String>)> = None;
    // The artifacts of the runs picked by run, branch or commit.
    let mut runs: BTreeMap<u64, Vec<String>> = BTreeMap::new();
    let mut picks = Vec::new();
    let mut missing = Vec::new();
    for (s, a) in legs {
        let name = farm::artifact_name(s.name, a);
        let head_key = farm::key(&head, s, a, &mut head_memo)?;
        let pick = match &o.source {
            Source::Run(id) => pick_in_run(
                s,
                a,
                *id,
                run_artifacts_memo(&mut runs, *id)?,
                format!("run {id}"),
            ),
            Source::Branch(b) => match newest_on_branch(artifacts_named(&name)?, b) {
                Some(f) => pick_in_run(
                    s,
                    a,
                    f.run_id,
                    run_artifacts_memo(&mut runs, f.run_id)?,
                    format!("newest run on {b} ({})", short(&f.head_sha)),
                ),
                None => None,
            },
            Source::Commit(c) => {
                let full = git_out(&["rev-parse", "--verify", &format!("{c}^{{commit}}")])
                    .unwrap_or_else(|_| c.clone());
                match artifacts_named(&name)?
                    .into_iter()
                    .find(|f| f.head_sha == full)
                {
                    Some(f) => pick_in_run(
                        s,
                        a,
                        f.run_id,
                        run_artifacts_memo(&mut runs, f.run_id)?,
                        format!("run of {}", short(&full)),
                    ),
                    None => match Tree::at(&full) {
                        Ok(t) => {
                            let k = farm::key(&t, s, a, &mut BTreeMap::new())?;
                            find_key(s.name, a, &k)?.map(|f| Pick {
                                stage: s,
                                arch: a,
                                run: f.run_id,
                                expected: Some(k),
                                marker: None,
                                what: format!(
                                    "same inputs as {} (built at {})",
                                    short(&full),
                                    short(&f.head_sha)
                                ),
                            })
                        }
                        Err(_) => None,
                    },
                }
            }
            Source::Default => {
                match find_key(s.name, a, &head_key)? {
                    Some(f) => Some(Pick {
                        stage: s,
                        arch: a,
                        run: f.run_id,
                        expected: Some(head_key.clone()),
                        marker: None,
                        what: format!("same inputs as HEAD (built at {})", short(&f.head_sha)),
                    }),
                    None => {
                        if base.is_none() {
                            let mb = git_out(&["merge-base", "HEAD", "origin/main"]).map_err(|e| {
                            Error::msg(format!("{e}\n(fetch-guest needs origin/main: git fetch origin main)"))
                        })?;
                            base = Some((Tree::at(&mb)?, BTreeMap::new()));
                        }
                        let (bt, bm) = base.as_mut().expect("set above");
                        let k = farm::key(bt, s, a, bm)?;
                        match find_key(s.name, a, &k)? {
                            Some(f) => {
                                eprintln!(
                                    "warning: {} {a}: HEAD changes the inputs of this stage; \
                                 fetching the outputs of the merge base with origin/main ({}), \
                                 which do not include those changes. Run the farm on your \
                                 branch (gh workflow run {} --ref <branch>) or build locally.",
                                    s.name,
                                    short(&bt.commit),
                                    farm::WORKFLOW
                                );
                                Some(Pick {
                                    stage: s,
                                    arch: a,
                                    run: f.run_id,
                                    expected: Some(k),
                                    marker: None,
                                    what: format!(
                                        "same inputs as the merge base {} (built at {})",
                                        short(&bt.commit),
                                        short(&f.head_sha)
                                    ),
                                })
                            }
                            None => None,
                        }
                    }
                }
            }
        };
        if matches!(o.source, Source::Default) {
            let dirty = farm::dirty_inputs(s)?;
            if !dirty.is_empty() {
                eprintln!(
                    "warning: {} {a}: uncommitted changes to its inputs are not in any farm build: {}",
                    s.name,
                    dirty.join(", ")
                );
            }
        }
        match pick {
            Some(p) => picks.push((p, head_key)),
            None => missing.push(format!("{} ({a})", s.name)),
        }
    }
    if !missing.is_empty() {
        let how = match &o.source {
            Source::Default => {
                "for the inputs of HEAD or of its merge base with origin/main".to_string()
            }
            Source::Run(id) => format!("in run {id}"),
            Source::Branch(b) => format!("on branch {b}"),
            Source::Commit(c) => format!("for commit {c}"),
        };
        return Err(Error::msg(format!(
            "no farm artifact {how} for: {}.\nRun the farm (gh workflow run {} --ref <branch>) \
             and fetch again when it is done, or build locally with aosp/tools/build_guest.py.",
            missing.join(", "),
            farm::WORKFLOW
        )));
    }
    for (p, head_key) in &picks {
        println!(
            "{} {}: run {} ({})\n  {}",
            p.stage.name, p.arch, p.run, p.what, p.stage.about
        );
        if o.dry_run {
            continue;
        }
        install(p, head_key)?;
    }
    if o.dry_run {
        println!("dry run: nothing downloaded");
    }
    Ok(())
}

fn short(sha: &str) -> &str {
    &sha[..12.min(sha.len())]
}

pub(crate) fn read_manifest(path: &Path) -> Result<Manifest> {
    let text = fs::read_to_string(path).context(|| format!("cannot read {}", path.display()))?;
    serde_json::from_str(&text).map_err(|e| Error::msg(format!("{}: {e}", path.display())))
}

fn safe_rel(p: &str) -> bool {
    p.starts_with("out/")
        && !p.contains('\\')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
        && !p.contains(':')
}

/// Checks a downloaded artifact against its manifest: every listed file with
/// its size and SHA-256, nothing else.
pub fn verify(dir: &Path, m: &Manifest) -> Result<()> {
    let mp = farm::manifest_path(&m.stage, &m.arch);
    let mut listed: Vec<&str> = m.files.iter().map(|f| f.path.as_str()).collect();
    listed.push(&mp);
    listed.sort();
    let mut found = Vec::new();
    walk_rel(dir, dir, &mut found)?;
    found.sort();
    if found != listed {
        let extra: Vec<_> = found
            .iter()
            .filter(|f| !listed.contains(&f.as_str()))
            .collect();
        let gone: Vec<_> = listed
            .iter()
            .filter(|f| !found.iter().any(|x| x == *f))
            .collect();
        return Err(Error::msg(format!(
            "artifact does not match its manifest: extra {extra:?}, missing {gone:?}"
        )));
    }
    for f in &m.files {
        if !safe_rel(&f.path) {
            return Err(Error::msg(format!("unsafe path in manifest: {}", f.path)));
        }
        let p = dir.join(&f.path);
        let size = fs::metadata(&p)?.len();
        if size != f.size || util::sha256_file(&p)? != f.sha256 {
            return Err(Error::msg(format!(
                "{}: size or SHA-256 differs from the manifest",
                f.path
            )));
        }
    }
    for r in &m.roots {
        if !safe_rel(r) {
            return Err(Error::msg(format!("unsafe root in manifest: {r}")));
        }
    }
    Ok(())
}

fn walk_rel(root: &Path, dir: &Path, out: &mut Vec<String>) -> Result<()> {
    for e in fs::read_dir(dir).context(|| format!("cannot read {}", dir.display()))? {
        let e = e?;
        if e.file_type()?.is_dir() {
            walk_rel(root, &e.path(), out)?;
        } else {
            out.push(
                e.path()
                    .strip_prefix(root)
                    .expect("walked below root")
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    Ok(())
}

fn up_to_date(root: &Path, stage: &str, arch: &str, key: &str) -> bool {
    let Ok(m) = read_manifest(&root.join(farm::manifest_path(stage, arch))) else {
        return false;
    };
    m.key == key
        && m.files
            .iter()
            .all(|f| fs::metadata(root.join(&f.path)).is_ok_and(|md| md.len() == f.size))
}

/// Warns when a stage picked by run was built from other inputs than HEAD.
fn warn_other_inputs(run: u64, stage: &str, arch: &str, key: &str, head_key: &str) {
    if key != head_key {
        eprintln!(
            "warning: {stage} {arch}: run {run} was built from other inputs than HEAD \
             (key {} vs {}); the outputs may not match your checkout",
            &key[..16.min(key.len())],
            &head_key[..16.min(head_key.len())]
        );
    }
}

fn install(p: &Pick, head_key: &str) -> Result<()> {
    let root = util::repo_root();
    let (stage, arch) = (p.stage.name, p.arch);
    // A pick made by run learns the key from the run's marker, so the
    // checkout, the machine cache and other worktrees can serve it too.
    let expected = match (&p.expected, &p.marker) {
        (Some(k), _) => Some(k.clone()),
        (None, Some(mk)) => match key_of_marker(p.run, stage, arch, mk) {
            Ok(k) => Some(k),
            Err(e) => {
                eprintln!("warning: {stage} {arch}: no key from {mk} ({e}); downloading");
                None
            }
        },
        (None, None) => None,
    };
    if p.expected.is_none()
        && let Some(k) = &expected
    {
        warn_other_inputs(p.run, stage, arch, k, head_key);
    }
    if let Some(k) = &expected
        && up_to_date(&root, stage, arch, k)
    {
        println!("  up to date (key {})", &k[..16]);
        return Ok(());
    }
    let dl: PathBuf = root
        .join("out")
        .join(".farm-download")
        .join(format!("{stage}-{arch}"));
    util::remove_dir_all_if_exists(&dl)?;
    fs::create_dir_all(&dl)?;
    let started = std::time::Instant::now();
    // Artifacts are shared by every worktree on this machine: one download
    // per key (ADR 0103).
    let cached = expected
        .as_deref()
        .and_then(|k| cache_dir(stage, arch, k));
    let from_cache = match &cached {
        Some(c) if c.join(farm::manifest_path(stage, arch)).is_file() => match copy_tree(c, &dl) {
            Ok(()) => true,
            Err(e) => {
                eprintln!(
                    "warning: the download cache {} is unusable: {e}",
                    c.display()
                );
                util::remove_dir_all_if_exists(&dl)?;
                fs::create_dir_all(&dl)?;
                false
            }
        },
        _ => false,
    };
    let from_cache = from_cache
        || expected
            .as_deref()
            .is_some_and(|k| from_other_checkout(stage, arch, k, &dl));
    if !from_cache {
        util::run(
            gh().args(["run", "download", &p.run.to_string(), "-n"])
                .arg(farm::artifact_name(stage, arch))
                .arg("-D")
                .arg(&dl),
        )?;
    }
    let m = read_manifest(&dl.join(farm::manifest_path(stage, arch)))?;
    if m.format != farm::FORMAT || m.stage != stage || m.arch != arch {
        return Err(Error::msg(format!(
            "run {}: the manifest is for {} {} (format {}), expected {stage} {arch} (format {})",
            p.run,
            m.stage,
            m.arch,
            m.format,
            farm::FORMAT
        )));
    }
    if let Some(k) = &expected {
        if &m.key != k {
            return Err(Error::msg(format!(
                "run {}: {stage} {arch} has key {}, expected {k}",
                p.run, m.key
            )));
        }
    } else {
        warn_other_inputs(p.run, stage, arch, &m.key, head_key);
    }
    verify(&dl, &m)?;
    if !from_cache && let Some(c) = cache_dir(stage, arch, &m.key) {
        // Filled under a temporary name, so a cache entry is complete.
        let tmp = c.with_extension("partial");
        let filled = util::remove_dir_all_if_exists(&tmp)
            .and_then(|()| copy_tree(&dl, &tmp))
            .and_then(|()| util::remove_dir_all_if_exists(&c))
            .and_then(|()| util::rename_with_retry(&tmp, &c).map_err(Error::from));
        if let Err(e) = filled {
            eprintln!("warning: not cached in {}: {e}", c.display());
            let _ = util::remove_dir_all_if_exists(&tmp);
        } else {
            prune_cache(stage, arch, &c);
        }
    }
    for r in &m.roots {
        util::remove_dir_all_if_exists(&root.join(r))?;
    }
    let mut moved = m.files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
    moved.push(farm::manifest_path(stage, arch));
    for rel in &moved {
        let (src, dst) = (dl.join(rel), root.join(rel));
        fs::create_dir_all(dst.parent().expect("paths below out/"))?;
        if dst.exists() {
            fs::remove_file(&dst)?;
        }
        util::rename_with_retry(&src, &dst)
            .or_else(|_| fs::copy(&src, &dst).map(|_| ()))
            .context(|| format!("installing {rel}"))?;
    }
    util::remove_dir_all_if_exists(&dl)?;
    println!(
        "  {} files, {:.1} MB, built at {} (run {}), installed{} in {:.0} s",
        m.files.len(),
        m.total_size as f64 / 1e6,
        short(&m.commit),
        m.run_id,
        if from_cache {
            " from this machine, no download,"
        } else {
            ""
        },
        started.elapsed().as_secs_f64()
    );
    Ok(())
}

/// The machine-wide copy of a stage's artifact for one key
/// (`out/guest-dev/farm-cache` of the main checkout), unless
/// `ANDRUNA_FARM_CACHE=0`.
fn cache_dir(stage: &str, arch: &str, key: &str) -> Option<PathBuf> {
    if std::env::var("ANDRUNA_FARM_CACHE").is_ok_and(|v| v == "0") {
        return None;
    }
    let home = crate::guest_dev::home().ok()?;
    Some(
        home.join("farm-cache")
            .join(format!("{stage}-{arch}-{}", &key[..16.min(key.len())])),
    )
}

/// Fills `dl` with the stage's files from another worktree (or the main
/// checkout) of this repository that installed the same key and still has
/// every file as its manifest lists it (size and SHA-256). True on success;
/// `dl` is left empty otherwise.
fn from_other_checkout(stage: &str, arch: &str, key: &str, dl: &Path) -> bool {
    if std::env::var("ANDRUNA_FARM_CACHE").is_ok_and(|v| v == "0") {
        return false;
    }
    let me = util::repo_root();
    let Ok(list) = util::output(Command::new("git").arg("-C").arg(&me).args([
        "worktree",
        "list",
        "--porcelain",
    ])) else {
        return false;
    };
    let mp = farm::manifest_path(stage, arch);
    for wt in list.lines().filter_map(|l| l.strip_prefix("worktree ")) {
        let wt = PathBuf::from(wt);
        if std::path::absolute(&wt).ok() == std::path::absolute(&me).ok() {
            continue;
        }
        let Ok(m) = read_manifest(&wt.join(&mp)) else {
            continue;
        };
        if m.key != key {
            continue;
        }
        let copied = m.files.iter().try_for_each(|f| -> Result<()> {
            if !safe_rel(&f.path) {
                return Err(Error::msg("unsafe path"));
            }
            let src = wt.join(&f.path);
            if fs::metadata(&src)?.len() != f.size {
                return Err(Error::msg("size differs"));
            }
            let dst = dl.join(&f.path);
            fs::create_dir_all(dst.parent().expect("below out/"))?;
            fs::copy(&src, &dst)?;
            Ok(())
        });
        let ok = copied.is_ok()
            && fs::create_dir_all(dl.join(&mp).parent().expect("manifest dir")).is_ok()
            && fs::copy(wt.join(&mp), dl.join(&mp)).is_ok()
            && verify(dl, &m).is_ok();
        if ok {
            println!(
                "  same key installed in {}; copied and verified",
                wt.display()
            );
            return true;
        }
        let _ = util::remove_dir_all_if_exists(dl);
        let _ = fs::create_dir_all(dl);
    }
    false
}

/// Keeps the two newest cache entries of a stage and arch.
fn prune_cache(stage: &str, arch: &str, keep: &Path) {
    let Some(dir) = keep.parent() else {
        return;
    };
    let prefix = format!("{stage}-{arch}-");
    let mut entries: Vec<(std::time::SystemTime, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().to_string();
            n.starts_with(&prefix) && n.len() == prefix.len() + 16
        })
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    entries.sort();
    entries.reverse();
    for (_, p) in entries.into_iter().skip(2) {
        if p != keep {
            let _ = util::remove_dir_all_if_exists(&p);
        }
    }
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    let mut files = Vec::new();
    walk_rel(from, from, &mut files)?;
    for rel in files {
        let dst = to.join(&rel);
        fs::create_dir_all(dst.parent().expect("below the tree"))?;
        fs::copy(from.join(&rel), &dst).context(|| format!("copying {rel}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closure_adds_dependencies_in_wave_order() {
        let c = closure(&["art".into()], &["arm64".into()]).unwrap();
        let names: Vec<String> = c.iter().map(|(s, a)| format!("{}-{a}", s.name)).collect();
        assert_eq!(names, ["sysroot-arm64", "java-any", "art-arm64"]);
        let c = closure(&["binder".into()], &["arm64".into()]).unwrap();
        let names: Vec<String> = c.iter().map(|(s, a)| format!("{}-{a}", s.name)).collect();
        assert_eq!(names, ["sysroot-arm64", "host-x64", "binder-arm64"]);
        let all = closure(&["all".into()], &["x64".into(), "arm64".into()]).unwrap();
        // java, libcore-tests and framework-java once, the others per
        // architecture.
        assert_eq!(all.len(), 3 + 2 * (STAGES.len() - 3));
    }

    #[test]
    fn found_list_keeps_this_repository_only() {
        let v = json!({"artifacts": [
            {"expired": false, "created_at": "2026-01-01T00:00:00Z",
             "workflow_run": {"id": 1, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "a", "head_branch": "main"}},
            {"expired": false, "created_at": "2026-01-02T00:00:00Z",
             "workflow_run": {"id": 2, "repository_id": 7, "head_repository_id": 8,
                              "head_sha": "b", "head_branch": "fork"}},
            {"expired": true, "created_at": "2026-01-03T00:00:00Z",
             "workflow_run": {"id": 3, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "c", "head_branch": "main"}},
            {"expired": false, "created_at": "2026-01-04T00:00:00Z",
             "workflow_run": {"id": 4, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "d", "head_branch": "x"}}
        ]});
        let f = found_list(&v);
        assert_eq!(f.iter().map(|f| f.run_id).collect::<Vec<_>>(), [4, 1]);
    }

    fn names(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn pick_by_run_carries_the_stage_marker() {
        let key = "0123456789abcdef".repeat(4);
        let art = farm::stage("art").unwrap();
        let framework = farm::stage("framework").unwrap();
        // `--run`: the run's artifacts as the API lists them.
        let listed = names(&[
            "guest-art-x64",
            &farm::marker_name("art", "x64", &key),
            "guest-framework-java-any",
            &farm::marker_name("framework-java", "any", &key),
            "guest-framework-x64",
        ]);
        let p = pick_in_run(art, "x64", 7, &listed, "run 7".into()).unwrap();
        assert_eq!((p.run, p.expected.as_deref()), (7, None));
        assert_eq!(
            p.marker.as_deref(),
            Some(format!("farm-key-art-x64-{}", &key[..32]).as_str())
        );
        // The outputs without a marker of their own (framework-java's does
        // not count): picked, downloaded without a key.
        let p = pick_in_run(framework, "x64", 7, &listed, "run 7".into()).unwrap();
        assert_eq!(p.marker, None);
        // Not in the run: no pick.
        assert!(pick_in_run(art, "arm64", 7, &listed, "run 7".into()).is_none());
        // Two markers for one stage: no key rather than a guess.
        let mut two = listed.clone();
        two.push(farm::marker_name("art", "x64", &"f".repeat(64)));
        let p = pick_in_run(art, "x64", 7, &two, "run 7".into()).unwrap();
        assert_eq!(p.marker, None);

        // `--branch`: the newest run of the branch, then the same pick.
        let v = json!({"artifacts": [
            {"name": "guest-art-x64", "expired": false, "created_at": "2026-01-01T00:00:00Z",
             "workflow_run": {"id": 1, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "a", "head_branch": "p3"}},
            {"name": "guest-art-x64", "expired": false, "created_at": "2026-01-03T00:00:00Z",
             "workflow_run": {"id": 3, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "c", "head_branch": "main"}},
            {"name": "guest-art-x64", "expired": false, "created_at": "2026-01-02T00:00:00Z",
             "workflow_run": {"id": 2, "repository_id": 7, "head_repository_id": 7,
                              "head_sha": "b", "head_branch": "p3"}}
        ]});
        let f = newest_on_branch(found_list(&v), "p3").unwrap();
        assert_eq!(f.run_id, 2);
        let run2 = json!({"artifacts": [
            {"name": "guest-art-x64", "expired": false},
            {"name": farm::marker_name("art", "x64", &key), "expired": false},
            {"name": farm::marker_name("art", "x64", &"e".repeat(64)), "expired": true}
        ]});
        let p = pick_in_run(art, "x64", f.run_id, &artifact_names(&run2), "p3".into()).unwrap();
        assert_eq!(p.run, 2);
        assert!(p.marker.is_some());
    }

    #[test]
    fn marker_key_reads_the_full_key() {
        let key = "0123456789abcdef".repeat(4);
        let marker = farm::marker_name("art", "x64", &key);
        let dir = std::env::temp_dir().join(format!("xtask-farm-marker-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let write = |stage: &str, key: &str| {
            let m = Manifest {
                format: farm::FORMAT,
                stage: stage.into(),
                arch: "x64".into(),
                key: key.into(),
                commit: "c".into(),
                git_ref: String::new(),
                run_id: String::new(),
                run_attempt: String::new(),
                created: 0,
                build_seconds: None,
                roots: Vec::new(),
                total_size: 0,
                files: Vec::new(),
            };
            fs::write(dir.join("art-x64.json"), serde_json::to_string(&m).unwrap()).unwrap();
        };
        write("art", &key);
        assert_eq!(marker_key(&dir, "art", "x64", &marker).unwrap(), key);
        // A key the marker's name does not start: never taken.
        write("art", &"f".repeat(64));
        assert!(marker_key(&dir, "art", "x64", &marker).is_err());
        // Another stage's manifest.
        write("binder", &key);
        assert!(marker_key(&dir, "art", "x64", &marker).is_err());
        // A marker name without a key part.
        write("art", &key);
        assert!(marker_key(&dir, "art", "x64", "farm-key-art-x64-").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn verify_checks_files_and_paths() {
        let dir = std::env::temp_dir().join(format!("xtask-farm-verify-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let f = dir.join("out/guest/x64/art-root/lib64/libx.so");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, b"abc").unwrap();
        let mut m = Manifest {
            format: farm::FORMAT,
            stage: "art".into(),
            arch: "x64".into(),
            key: "k".into(),
            commit: "c".into(),
            git_ref: String::new(),
            run_id: String::new(),
            run_attempt: String::new(),
            created: 0,
            build_seconds: None,
            roots: vec!["out/guest/x64/art-root".into()],
            total_size: 3,
            files: vec![farm::FileEntry {
                path: "out/guest/x64/art-root/lib64/libx.so".into(),
                size: 3,
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            }],
        };
        let mp = dir.join(farm::manifest_path("art", "x64"));
        fs::create_dir_all(mp.parent().unwrap()).unwrap();
        fs::write(&mp, "{}").unwrap();
        verify(&dir, &m).unwrap();
        m.files[0].sha256 = "00".into();
        assert!(verify(&dir, &m).is_err());
        m.files[0].sha256 =
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into();
        fs::write(dir.join("out/extra"), b"x").unwrap();
        assert!(verify(&dir, &m).is_err());
        fs::remove_file(dir.join("out/extra")).unwrap();
        m.roots = vec!["out/../..".into()];
        assert!(verify(&dir, &m).is_err());
        fs::remove_dir_all(&dir).unwrap();
        assert!(safe_rel("out/guest/x64/art-root"));
        assert!(!safe_rel("C:/x"));
        assert!(!safe_rel("out/a/../../b"));
    }
}
