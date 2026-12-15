//! Which commits the reset check calls "on no remote": against real repositories with several
//! remotes, branches that track another remote and branches that share commits.

use std::path::{Path, PathBuf};

use super::check;
use super::repos;
use super::tests::World;

fn commit(world: &World, repo: &Path, file: &str) {
    world.put(&repo.join(file), "x\n");
    world.git(repo, &["add", "-A"]);
    world.git(repo, &["commit", "-q", "-m", file]);
}

/// `~/code/<name>` with one commit on `origin/main`, tracking it.
fn tracked(world: &World, name: &str) -> PathBuf {
    world.repo(name)
}

fn read(world: &World, repo: &Path) -> repos::Repo {
    repos::read(repo, &world.home, false)
}

fn check_note(world: &World, kind: &str) -> Option<String> {
    let opts = check::Options {
        roots: vec![world.home.join("code")],
        tick: vec![],
        untick: vec![],
        ack: vec![],
        since: false,
    };
    let data = check::run(&world.ctx(), &opts).unwrap();
    data["blockers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["kind"] == kind)
        .map(|b| b["note"].as_str().unwrap().to_string())
}

#[test]
fn test01_a_commit_pushed_to_another_remote_than_the_upstream_is_on_a_remote() {
    let world = World::new();
    let repo = tracked(&world, "multi");
    let second = world.bare("multi-second");
    world.git(
        &repo,
        &["remote", "add", "second", &second.to_string_lossy()],
    );
    commit(&world, &repo, "a.txt");
    world.git(&repo, &["push", "-q", "second", "main"]);
    let read = read(&world, &repo);
    assert_eq!(read.ahead, 1, "it is still ahead of its own upstream");
    assert_eq!(read.unpushed_commits(), 0);
    assert!(read.unpushed.is_empty() && read.never_pushed.is_empty());
    assert_eq!(check_note(&world, "unpushed"), None);
}

#[test]
fn test02_a_branch_tracking_one_remote_is_pushed_when_the_other_remote_has_its_commits() {
    let world = World::new();
    let repo = tracked(&world, "fork");
    let upstream = world.bare("fork-upstream");
    world.git(
        &repo,
        &["remote", "add", "upstream", &upstream.to_string_lossy()],
    );
    world.git(&repo, &["push", "-q", "upstream", "main"]);
    world.git(&repo, &["branch", "-q", "-u", "upstream/main"]);
    commit(&world, &repo, "a.txt");
    commit(&world, &repo, "b.txt");
    world.git(&repo, &["push", "-q", "origin", "main"]);
    let read = read(&world, &repo);
    assert_eq!(read.upstream.as_deref(), Some("upstream/main"));
    assert_eq!(read.ahead, 2);
    assert_eq!(read.unpushed_commits(), 0);
    assert_eq!(check_note(&world, "unpushed"), None);
}

#[test]
fn test03_a_commit_on_no_remote_is_unpushed_even_when_another_remote_has_older_ones() {
    let world = World::new();
    let repo = tracked(&world, "mixed");
    let second = world.bare("mixed-second");
    world.git(
        &repo,
        &["remote", "add", "second", &second.to_string_lossy()],
    );
    commit(&world, &repo, "a.txt");
    world.git(&repo, &["push", "-q", "second", "main"]);
    commit(&world, &repo, "b.txt");
    let read = read(&world, &repo);
    assert_eq!(read.unpushed_commits(), 1);
    assert_eq!(
        read.unpushed,
        [repos::BranchAhead {
            branch: "main".into(),
            ahead: 1
        }]
    );
}

#[test]
fn test04_a_commit_shared_by_several_branches_is_counted_once() {
    let world = World::new();
    let repo = tracked(&world, "shared");
    commit(&world, &repo, "x.txt");
    for branch in ["one", "two"] {
        world.git(&repo, &["checkout", "-q", "-b", branch, "main"]);
        world.git(&repo, &["branch", "-q", "-u", "origin/main"]);
        commit(&world, &repo, &format!("{branch}.txt"));
    }
    world.git(&repo, &["checkout", "-q", "main"]);
    let read = read(&world, &repo);
    let ahead: Vec<(&str, u64)> = read
        .unpushed
        .iter()
        .map(|b| (b.branch.as_str(), b.ahead))
        .collect();
    assert_eq!(ahead, [("main", 1), ("one", 2), ("two", 2)]);
    assert_eq!(read.unpushed_commits(), 3, "x.txt, one.txt and two.txt");
    assert_eq!(
        check_note(&world, "unpushed").as_deref(),
        Some("3 commits are on no remote")
    );
}

#[test]
fn test05_a_branch_without_an_upstream_stays_in_never_pushed_and_out_of_the_commit_count() {
    let world = World::new();
    let repo = tracked(&world, "fresh");
    world.git(&repo, &["checkout", "-q", "-b", "wip"]);
    commit(&world, &repo, "wip.txt");
    world.git(&repo, &["checkout", "-q", "main"]);
    let read = read(&world, &repo);
    assert_eq!(read.never_pushed, ["wip"]);
    assert_eq!(read.unpushed_commits(), 0);
}
