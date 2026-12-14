// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.
#![feature(rustc_private)]
#![feature(default_field_values)]
#![warn(unused_extern_crates)]

dylint_linting::dylint_library!();

extern crate rustc_ast;
extern crate rustc_attr_ir;
extern crate rustc_hir;
extern crate rustc_lint;
extern crate rustc_lint_defs;
extern crate rustc_session;
extern crate rustc_span;
mod init;
mod symbols;

#[expect(clippy::no_mangle_with_rust_abi)]
#[unsafe(no_mangle)]
pub fn register_lints(_: &rustc_session::Session, lint_store: &mut rustc_lint::LintStore) {
    symbols::intern();
    lint_store.register_lints(&[
        init::ACCESSING_INIT_FROM_NON_INIT,
        init::CALLING_INIT_FROM_NON_INIT,
    ]);
    lint_store.register_late_lint_mod_pass(Box::new(|_| Box::new(init::InitLintPass)));
}

#[test]
fn ui() {
    dylint_testing::ui_test_examples(env!("CARGO_PKG_NAME"));
}
