// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright (C) 2026 Memy Linux contributors
use std::process::{Command, Output};

fn run_probe(case: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_memy-pe-demo-runner"))
        .arg("--probe")
        .arg(case)
        .output()
        .expect("processo de demonstração iniciado")
}

#[test]
fn fixed_pe_fixture_exits_with_code_42() {
    let result = run_probe("exit42");
    assert_eq!(result.status.code(), Some(42));
    assert_eq!(result.stdout, b"Memy Windows console API demo\n");
}

#[test]
fn dynamic_loader_resolves_imports_in_a_different_order() {
    let result = run_probe("dynamic-api");
    assert_eq!(result.status.code(), Some(42));
    assert_eq!(result.stdout, b"Memy Windows console API demo\n");
}

#[test]
fn unknown_import_is_rejected_before_execution() {
    let result = run_probe("unknown-import");
    assert_eq!(result.status.code(), Some(126));
}

#[test]
fn fault_is_confined_to_the_child_process() {
    let result = run_probe("fault");
    assert_eq!(result.status.code(), Some(132)); // 128 + SIGILL (4).
}

#[test]
fn wall_timeout_kills_only_the_child_process() {
    let result = run_probe("timeout");
    assert_eq!(result.status.code(), Some(124));
}

#[test]
fn cpu_limit_terminates_a_spinning_child() {
    let result = run_probe("cpu");
    assert_eq!(result.status.code(), Some(152)); // 128 + SIGXCPU (24).
}

#[test]
fn seccomp_blocks_a_write_system_call() {
    let result = run_probe("blocked-syscall");
    assert_eq!(result.status.code(), Some(159)); // 128 + SIGSYS (31).
}
