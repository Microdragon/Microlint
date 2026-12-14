use rustc_span::Symbol;
use std::sync::LazyLock;

pub static INIT_TEXT: LazyLock<Symbol> = LazyLock::new(|| Symbol::intern(".init.text"));
pub static INIT_RODATA: LazyLock<Symbol> = LazyLock::new(|| Symbol::intern(".init.rodata"));
pub static INIT_DATA: LazyLock<Symbol> = LazyLock::new(|| Symbol::intern(".init.data"));

pub fn intern() {
    LazyLock::force(&INIT_TEXT);
}
