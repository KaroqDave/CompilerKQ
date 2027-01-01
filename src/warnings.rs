//! Warning options, with the names and groups that gcc uses for them.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// A macro that replaces another one. gcc has no name for it.
    Macro,
    Cpp,
    CharSubscripts,
    DanglingElse,
    EmptyBody,
    Format,
    FormatContainsNul,
    FormatExtraArgs,
    FormatZeroLength,
    Main,
    Parentheses,
    PointerSign,
    ReturnType,
    UnusedButSetParameter,
    UnusedButSetVariable,
    UnusedConstVariable,
    UnusedFunction,
    UnusedLabel,
    UnusedParameter,
    UnusedValue,
    UnusedVariable,
}

use Flag::*;

// In the order of the enum. An option with a level shows a trailing '='.
const NAMES: [(Flag, &str); 21] = [
    (Macro, ""),
    (Cpp, "cpp"),
    (CharSubscripts, "char-subscripts"),
    (DanglingElse, "dangling-else"),
    (EmptyBody, "empty-body"),
    (Format, "format="),
    (FormatContainsNul, "format-contains-nul"),
    (FormatExtraArgs, "format-extra-args"),
    (FormatZeroLength, "format-zero-length"),
    (Main, "main"),
    (Parentheses, "parentheses"),
    (PointerSign, "pointer-sign"),
    (ReturnType, "return-type"),
    (UnusedButSetParameter, "unused-but-set-parameter"),
    (UnusedButSetVariable, "unused-but-set-variable"),
    (UnusedConstVariable, "unused-const-variable="),
    (UnusedFunction, "unused-function"),
    (UnusedLabel, "unused-label"),
    (UnusedParameter, "unused-parameter"),
    (UnusedValue, "unused-value"),
    (UnusedVariable, "unused-variable"),
];

// Other warnings of gcc that build files commonly ask for. kqcc accepts
// the options but never reports these. Some of them are errors already.
const ACCEPTED: &str = "
    abi absolute-value address address-of-packed-member aggregate-return
    aggressive-loop-optimizations alloc-size-larger-than alloc-zero
    alloca alloca-larger-than arith-conversion array-bounds
    array-compare array-parameter attribute-alias attribute-warning
    attributes bad-function-cast bidi-chars bool-compare bool-operation
    builtin-declaration-mismatch builtin-macro-redefined c++-compat
    c11-c2x-compat c90-c99-compat c99-c11-compat calloc-transposed-args
    cannot-profile cast-align cast-function-type cast-qual chkp
    clobbered comment comments complain-wrong-lang conversion
    coverage-invalid-line-number coverage-mismatch dangling-pointer
    date-time declaration-after-statement
    declaration-missing-parameter-type deprecated
    deprecated-declarations designated-init disabled-optimization
    discarded-array-qualifiers discarded-qualifiers div-by-zero
    double-promotion duplicate-decl-specifier duplicated-branches
    duplicated-cond endif-labels enum-compare enum-conversion
    enum-int-mismatch error-implicit-function-declaration
    expansion-to-defined fatal-errors flex-array-member-not-at-end
    float-conversion float-equal format-diag format-nonliteral
    format-overflow format-security format-signedness format-truncation
    format-y2k frame-address frame-larger-than free-nonheap-object
    global-constructors hardened hsa if-not-aligned ignored-attributes
    ignored-qualifiers implicit implicit-fallthrough
    implicit-function-declaration implicit-int import
    incompatible-pointer-types infinite-recursion init-self inline
    int-conversion int-in-bool-context int-to-pointer-cast
    invalid-memory-model invalid-pch invalid-utf8 jump-misses-init
    larger-than logical-not-parentheses logical-op long-long
    lto-type-mismatch maybe-uninitialized memset-elt-size
    memset-transposed-args misleading-indentation mismatched-dealloc
    missing-attributes missing-braces missing-declarations
    missing-field-initializers missing-format-attribute
    missing-include-dirs missing-noreturn missing-parameter-type
    missing-profile missing-prototypes missing-variable-declarations
    mudflap multichar multistatement-macros narrowing nested-externs
    nonnull nonnull-compare normalized null-dereference odr
    old-style-declaration old-style-definition openacc-parallelism
    openmp-simd overflow overlength-strings override-init
    override-init-side-effects packed packed-bitfield-compat
    packed-not-aligned padded pedantic pointer-arith pointer-compare
    pointer-to-int-cast pragmas prio-ctor-dtor psabi
    redundant-decls restrict return-local-addr scalar-storage-order
    sequence-point shadow shadow-compatible-local shadow-local
    shift-count-negative shift-count-overflow shift-negative-value
    shift-overflow sign-compare sign-conversion sizeof-array-argument
    sizeof-array-div sizeof-pointer-div sizeof-pointer-memaccess
    stack-protector stack-usage strict-aliasing strict-flex-arrays
    strict-overflow strict-prototypes string-compare stringop-overflow
    stringop-overread stringop-truncation suggest-attribute
    suggest-final-methods suggest-final-types switch switch-bool
    switch-default switch-enum switch-outside-range switch-unreachable
    sync-nand system-headers tautological-compare traditional
    traditional-conversion trampolines trigraphs trivial-auto-var-init
    tsan type-limits undef unicode uninitialized unknown-pragmas
    unknown-warning-option unreachable-code unsafe-loop-optimizations
    unsuffixed-float-constants unused-local-typedefs unused-macros
    unused-result use-after-free varargs variadic-macros
    vector-operation-performance vla vla-larger-than vla-parameter
    volatile-register-var write-strings xor-used-as-pow
    zero-length-bounds";

fn known(name: &str) -> bool {
    matches!(name, "all" | "extra" | "unused" | "format")
        || NAMES
            .iter()
            .any(|(_, n)| !n.is_empty() && n.trim_end_matches('=') == name)
        || name.starts_with("analyzer-")
        || ACCEPTED.split_ascii_whitespace().any(|n| n == name)
}

/// The groups that a warning belongs to, innermost first.
fn groups(flag: Flag) -> &'static [&'static str] {
    match flag {
        Macro | Cpp => &[],
        EmptyBody => &["extra"],
        CharSubscripts | Main | Parentheses | PointerSign | ReturnType | Format => &["all"],
        DanglingElse => &["parentheses", "all"],
        FormatContainsNul | FormatExtraArgs | FormatZeroLength => &["format", "all"],
        UnusedConstVariable => &["unused-variable", "unused", "all"],
        UnusedButSetVariable | UnusedFunction | UnusedLabel | UnusedValue | UnusedVariable => {
            &["unused", "all"]
        }
        // These need -Wextra and one of the others.
        UnusedButSetParameter | UnusedParameter => &["unused", "all", "extra"],
    }
}

/// The options in command line order.
#[derive(Default)]
pub struct Options {
    silent: bool,
    enabled: Vec<(String, bool)>,
    fatal: bool,
    errors: Vec<(String, bool)>,
}

fn last(list: &[(String, bool)], name: &str) -> Option<bool> {
    list.iter()
        .rev()
        .find(|(n, _)| n == name)
        .map(|&(_, on)| on)
}

impl Options {
    /// Takes an option about warnings, or leaves it to the caller.
    pub fn option(&mut self, arg: &str) -> Result<bool, String> {
        match arg {
            "-w" => self.silent = true,
            "-pedantic" => {}
            _ => return self.named(arg),
        }
        Ok(true)
    }

    pub fn silent(&self) -> bool {
        self.silent
    }

    fn named(&mut self, arg: &str) -> Result<bool, String> {
        let Some(name) = arg.strip_prefix("-W") else {
            return Ok(false);
        };
        // These pass options on to the preprocessor, assembler or linker.
        if matches!(name.as_bytes(), [b'p' | b'a' | b'l', b',', ..]) {
            return Ok(false);
        }
        let name = if name.is_empty() { "extra" } else { name };
        let (name, on) = match name.strip_prefix("no-") {
            Some(name) => (name, false),
            None => (name, true),
        };
        if name == "error" {
            self.fatal = on;
            return Ok(true);
        }
        let (name, error) = match name.strip_prefix("error=") {
            Some(name) => (name, true),
            None => (name, false),
        };
        // The level 0 turns a warning off. Other levels are all the same.
        let (name, level) = name.split_once('=').unwrap_or((name, "1"));
        let on = on && level != "0";
        if !known(name) {
            // Like gcc, let a build file turn off what does not exist.
            if on {
                return Err(format!("unknown warning option '{arg}'"));
            }
            return Ok(true);
        }
        if error {
            self.errors.push((name.to_owned(), on));
        }
        if on || !error {
            self.enabled.push((name.to_owned(), on));
        }
        Ok(true)
    }

    pub fn settings(&self) -> Settings {
        let mut settings = Settings::default();
        if self.silent {
            return settings;
        }
        for (flag, name) in NAMES {
            let name = name.trim_end_matches('=');
            // A specific option wins over its group, in whichever order
            // they come.
            let find = |list| {
                let mut names = std::iter::once(&name).chain(groups(flag));
                names.find_map(|name| last(list, name))
            };
            let mut enabled = find(&self.enabled).unwrap_or(matches!(flag, Macro | Cpp));
            let on = |name| last(&self.enabled, name);
            if matches!(flag, UnusedParameter | UnusedButSetParameter) && on(name).is_none() {
                let unused = on("unused").or(on("all"));
                enabled = on("extra") == Some(true) && unused == Some(true);
            }
            let bit = 1 << flag as u32;
            if enabled {
                settings.enabled |= bit;
                if find(&self.errors).unwrap_or(self.fatal) {
                    settings.errors |= bit;
                }
            }
        }
        settings
    }
}

/// What to report for one translation unit.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Settings {
    enabled: u32,
    errors: u32,
}

impl Settings {
    const DEFAULT: Self = Self {
        enabled: 1 << Macro as u32 | 1 << Cpp as u32,
        errors: 0,
    };

    pub fn enabled(self, flag: Flag) -> bool {
        self.enabled & 1 << flag as u32 != 0
    }

    /// Whether the parser has anything to look for.
    pub fn parser(self) -> bool {
        self.enabled & !Self::DEFAULT.enabled != 0
    }

    /// Distinguishes cached objects, which keep their warnings. Nothing for
    /// the default settings.
    pub fn key(self) -> Option<[u8; 8]> {
        let word = u64::from(self.enabled) << 32 | u64::from(self.errors);
        (self != Self::DEFAULT).then_some(word.to_le_bytes())
    }

    /// How to introduce the message and what to put after it.
    pub fn label(self, flag: Flag) -> (bool, String) {
        let name = NAMES[flag as usize].1;
        if self.errors & 1 << flag as u32 != 0 {
            let name = if name.is_empty() {
                ""
            } else {
                &format!("={name}")
            };
            (true, format!(" [-Werror{name}]"))
        } else {
            (false, format!(" [-W{name}]"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(args: &str) -> Settings {
        let mut options = Options::default();
        for arg in args.split_whitespace() {
            assert!(options.option(arg).unwrap(), "{arg}");
        }
        options.settings()
    }

    #[test]
    fn names_follow_the_enum() {
        for (i, (flag, _)) in NAMES.iter().enumerate() {
            assert_eq!(*flag as usize, i);
        }
    }

    #[test]
    fn specific_options_win_over_groups() {
        assert!(settings("").key().is_none());
        assert!(!settings("").parser());
        assert!(!settings("-Wall -w").parser());
        let on = |args, flag| settings(args).enabled(flag);
        assert!(on("-Wall", UnusedVariable));
        assert!(!on("-Wno-unused-variable -Wall", UnusedVariable));
        assert!(!on("-Wall -Wno-unused-variable", UnusedConstVariable));
        assert!(!on("-Wall -Wno-unused", UnusedLabel));
        assert!(on("-Wall -Wno-unused -Wunused-label", UnusedLabel));
        assert!(!on("-Wall", UnusedParameter));
        assert!(!on("-Wextra", UnusedParameter));
        assert!(on("-W -Wall", UnusedParameter));
        assert!(!on("-Wformat=0 -Wall", FormatExtraArgs));
        assert!(on("-Wformat=2", FormatExtraArgs));
        assert!(!on("-Wno-cpp", Cpp));
    }

    #[test]
    fn errors_need_an_enabled_warning() {
        let error = |args, flag| settings(args).label(flag).0;
        assert!(error("-Wall -Werror", ReturnType));
        assert!(!error("-Werror", ReturnType));
        assert!(error("-Werror=return-type", ReturnType));
        assert!(!error("-Wall -Werror -Wno-error=return-type", ReturnType));
        assert!(!error("-Wall -Werror -Wno-error", ReturnType));
        assert!(error("-Werror=unused", UnusedLabel));
        assert!(error("-Werror=parentheses", DanglingElse));
        assert!(error("-Werror=extra", EmptyBody));
        assert!(error("-Werror=all", UnusedLabel));
        assert!(!error("-Werror=all", Cpp));
        assert!(error("-Werror", Cpp));
    }

    #[test]
    fn unknown_options() {
        let mut options = Options::default();
        assert!(options.option("-Wno-such-warning").unwrap());
        assert!(options.option("-Wsuch-warning").is_err());
        assert!(options.option("-Wstrict-prototypes").unwrap());
        assert!(!options.option("-Wl,--start-group").unwrap());
        assert!(!options.option("-O2").unwrap());
        assert!(options.settings().key().is_none());
    }
}
