// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use rustc_hir::def::Res;
use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::Visitor;
use rustc_hir::{ExprKind, PatKind, QPath, StmtKind};
use rustc_lint_defs::Applicability;

use crate::symbols;

rustc_lint_defs::declare_lint! {
    /// ### What it does
    ///
    /// Checks for access to statics marked as `#[init]` from functions not marked as `#[init]`.
    ///
    /// ### Why is this bad?
    ///
    /// Statics marked as `#[init]` should only be accessed from `#[init]` functions,
    /// since they might be unmapped from the kernel once the init phase completes.
    ///
    /// ### Example
    ///
    /// ```rust,no_run
    /// #[unsafe(link_section = ".init.rodata")]
    /// static FOO: u32 = 0;
    ///
    /// fn bar() -> u32 {
    ///     FOO + 5
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,no_run
    /// #[unsafe(link_section = ".init.rodata")]
    /// static FOO: u32 = 0;
    ///
    /// #[unsafe(link_section = ".init.text")]
    /// fn bar() -> u32 {
    ///     FOO + 5
    /// }
    /// ```
    pub ACCESSING_INIT_FROM_NON_INIT,
    Deny,
    "access of a static marked as `#[init]` from a non-`#[init]` function",
}

rustc_lint_defs::declare_lint! {
    /// ### What it does
    ///
    /// Checks for calls to functions marked as `#[init]` from functions not marked as `#[init]`.
    ///
    /// ### Why is this bad?
    ///
    /// Functions marked as `#[init]` should only be called from other `#[init]` functions,
    /// since they might be unmapped from the kernel once the init phase completes.
    ///
    /// ### Known problems
    ///
    /// It does not detect indirect function calls through functions pointers or closures,
    /// since the information if they are marked as `#[init]` or not is lost on conversion.
    ///
    /// ### Example
    ///
    /// ```rust,no_run
    /// #[unsafe(link_section = ".init.text")]
    /// fn foo() {}
    ///
    /// fn bar() {
    ///     foo();
    /// }
    /// ```
    ///
    /// Use instead:
    ///
    /// ```rust,no_run
    /// #[unsafe(link_section = ".init.text")]
    /// fn foo() {}
    ///
    /// #[unsafe(link_section = ".init.text")]
    /// fn bar() {
    ///     foo();
    /// }
    /// ```
    pub CALLING_INIT_FROM_NON_INIT,
    Deny,
    "call to a function marked `#[init]` from a non-`#[init]` function",
}

rustc_lint_defs::declare_lint_pass! {
    InitLintPass => [ACCESSING_INIT_FROM_NON_INIT, CALLING_INIT_FROM_NON_INIT]
}

impl<'tcx> rustc_lint::LateLintPass<'tcx> for InitLintPass {
    fn check_fn(
        &mut self,
        cx: &rustc_lint::LateContext<'tcx>,
        _: rustc_hir::intravisit::FnKind<'tcx>,
        _: &'tcx rustc_hir::FnDecl<'tcx>,
        body: &'tcx rustc_hir::Body<'tcx>,
        span: rustc_span::Span,
        def_id: rustc_span::def_id::LocalDefId,
    ) {
        if let Some(link_section) =
            rustc_attr_ir::find_attr!(cx.tcx, def_id, LinkSection { name } => *name)
            && link_section == *crate::symbols::INIT_TEXT
        {
            return;
        }

        let mut visitor = InitVisitor {
            cx: &cx,
            caller_span: span.shrink_to_lo(),
        };

        visitor.visit_expr(body.value);
    }
}

struct InitVisitor<'a, 'tcx> {
    cx: &'a rustc_lint::LateContext<'tcx>,
    caller_span: rustc_span::Span,
}

impl<'tcx> Visitor<'tcx> for InitVisitor<'_, 'tcx> {
    fn visit_expr(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>) -> Self::Result {
        match expr.kind {
            ExprKind::AddrOf(_, _, inner) => {
                self.lint_static_if_init(inner, expr.span);
            }
            ExprKind::Call(target, _) => {
                if let ExprKind::Path(path) = &target.kind
                    && let Res::Def(_, def_id) =
                        self.cx.typeck_results().qpath_res(path, target.hir_id)
                {
                    self.lint_fn_if_init(def_id, expr.span);
                }
            }
            ExprKind::MethodCall(_, receiver, _, _) => {
                if let Some(def_id) = self.cx.typeck_results().type_dependent_def_id(expr.hir_id) {
                    self.lint_fn_if_init(def_id, expr.span);
                }

                self.lint_static_if_init(receiver, expr.span);
            }
            _ => {}
        }
        rustc_hir::intravisit::walk_expr(self, expr);
    }

    fn visit_stmt(&mut self, stmt: &'tcx rustc_hir::Stmt<'tcx>) -> Self::Result {
        if let StmtKind::Let(loc) = stmt.kind
            && let PatKind::Binding(ba, _, _, _) = loc.pat.kind
            && let rustc_ast::ByRef::Yes(_, _) = ba.0
            && let Some(init) = loc.init
        {
            self.lint_static_if_init(init, init.span);
        }
        rustc_hir::intravisit::walk_stmt(self, stmt);
    }

    fn visit_ty(&mut self, _: &'tcx rustc_hir::Ty<'tcx, rustc_hir::AmbigArg>) -> Self::Result {}
    fn visit_pat(&mut self, _: &'tcx rustc_hir::Pat<'tcx>) -> Self::Result {}
    fn visit_qpath(
        &mut self,
        _: &'tcx QPath<'tcx>,
        _: rustc_hir::HirId,
        _: rustc_span::Span,
    ) -> Self::Result {
    }
    fn visit_nested_item(&mut self, _: rustc_hir::ItemId) -> Self::Result {}
}

impl<'tcx> InitVisitor<'_, 'tcx> {
    fn lint_fn_if_init(&self, def_id: DefId, span: rustc_span::Span) {
        if let Some(link_section) =
            rustc_attr_ir::find_attr!(self.cx.tcx, def_id, LinkSection { name } => *name)
            && link_section == *crate::symbols::INIT_TEXT
        {
            clippy_utils::diagnostics::span_lint_and_then(
                self.cx,
                CALLING_INIT_FROM_NON_INIT,
                span,
                "calling a function marked as `#[init]` from a non-`#[init]` function",
                |diag| {
                    diag.span_suggestion(
                        self.caller_span,
                        "consider marking the calling function as `#[init]` too",
                        "#[init]\n",
                        Applicability::MaybeIncorrect,
                    );
                },
            );
        }
    }

    fn lint_static_if_init(
        &self,
        mut expr: &'tcx rustc_hir::Expr<'tcx>,
        mut error_span: rustc_span::Span,
    ) {
        if error_span.from_expansion() {
            error_span = expr.span;
        }

        while let ExprKind::Field(e, _) = expr.kind {
            expr = e;
        }

        if let ExprKind::Path(q_path) = expr.kind
            && let QPath::Resolved(_, path) = q_path
            && let Res::Def(_, def_id) = path.res
            && let Some(link_section) =
                rustc_attr_ir::find_attr!(self.cx.tcx, def_id, LinkSection { name } => *name)
            && (link_section == *symbols::INIT_DATA || link_section == *symbols::INIT_RODATA)
        {
            clippy_utils::diagnostics::span_lint_and_then(
                self.cx,
                ACCESSING_INIT_FROM_NON_INIT,
                error_span,
                "accessing a static marked as `#[init]` from a non-`#[init]` function",
                |diag| {
                    diag.span_suggestion(
                        self.caller_span,
                        "consider marking the accessing function as `#[init]` too",
                        "#[init]\n",
                        Applicability::MaybeIncorrect,
                    );
                },
            );
        }
    }
}
