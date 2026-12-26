//! Calculus mode: structure insertion. Ten live keys cover derivatives, differentials,
//! summations, products, trig (forward + inverse), powers, constants, infinity and variables;
//! related variants live behind long-press overlays. Five honest `Future` placeholders mark
//! clearly-later operations. Numeric entry and arithmetic use Basic (swipe down) with the
//! expression and cursor preserved — keeping this mode purposeful and its keys large.
//!
//! The shared editing row is rendered by the keyboard container, not here.

use crate::components::key_button::{
    GroupOption, GroupSpec, KeyAction, KeyGrid, KeyKind, KeySpec,
};
use dioxus::prelude::*;

const DERIVATIVES: &[GroupOption] = &[
    GroupOption::new("d/dx", "diff(x,)"),
    GroupOption::new("d\u{00b2}/dx\u{00b2}", "diff(x,2,)"),
    GroupOption::new("\u{2202}/\u{2202}x", "pdiff(x,)"),
    GroupOption::new("\u{2202}\u{00b2}/\u{2202}x\u{00b2}", "pdiff(x,2,)"),
];

const DIFFERENTIALS: &[GroupOption] = &[
    GroupOption::new("dx", "d(x)"),
    GroupOption::new("dy", "d(y)"),
    GroupOption::new("dz", "d(z)"),
    GroupOption::new("dy/dx", "d(y)/d(x)"),
];

const SUMS: &[GroupOption] = &[
    GroupOption::new("\u{2211}", "sum(k,1,,)"),
    GroupOption::new("\u{2211}\u{221e}", "sum(k,1,inf,)"),
];

const PRODUCTS: &[GroupOption] = &[
    GroupOption::new("\u{220f}", "prod(k,1,,)"),
    GroupOption::new("\u{220f}\u{221e}", "prod(k,1,inf,)"),
];

const TRIG: &[GroupOption] = &[
    GroupOption::new("sin", "sin()"),
    GroupOption::new("cos", "cos()"),
    GroupOption::new("tan", "tan()"),
    GroupOption::new("cot", "cot()"),
    GroupOption::new("sec", "sec()"),
    GroupOption::new("csc", "csc()"),
];

const INV_TRIG: &[GroupOption] = &[
    GroupOption::new("sin\u{207b}\u{00b9}", "asin()"),
    GroupOption::new("cos\u{207b}\u{00b9}", "acos()"),
    GroupOption::new("tan\u{207b}\u{00b9}", "atan()"),
    GroupOption::new("cot\u{207b}\u{00b9}", "acot()"),
    GroupOption::new("sec\u{207b}\u{00b9}", "asec()"),
    GroupOption::new("csc\u{207b}\u{00b9}", "acsc()"),
];

const POWERS: &[GroupOption] = &[
    GroupOption::new("x\u{00b2}", "^2"),
    GroupOption::new("x\u{00b3}", "^3"),
    GroupOption::new("x\u{02b8}", "^"),
];

const CONSTANTS: &[GroupOption] = &[
    GroupOption::new("\u{03c0}", "pi"),
    GroupOption::new("e", "e"),
    GroupOption::new("i", "i"),
];

const VARIABLES: &[GroupOption] = &[
    GroupOption::new("x", "x"),
    GroupOption::new("y", "y"),
    GroupOption::new("z", "z"),
    GroupOption::new("k", "k"),
    GroupOption::new("n", "n"),
    GroupOption::new("t", "t"),
];

const DERIVATIVE_GROUP: GroupSpec = GroupSpec::new("d/dx", KeyKind::Action, DERIVATIVES);
const DIFFERENTIAL_GROUP: GroupSpec = GroupSpec::new("dx", KeyKind::Action, DIFFERENTIALS);
const SUM_GROUP: GroupSpec = GroupSpec::new("\u{2211}", KeyKind::Action, SUMS);
const PROD_GROUP: GroupSpec = GroupSpec::new("\u{220f}", KeyKind::Action, PRODUCTS);
const TRIG_GROUP: GroupSpec = GroupSpec::new("sin", KeyKind::Action, TRIG);
const INV_TRIG_GROUP: GroupSpec = GroupSpec::new("sin\u{207b}\u{00b9}", KeyKind::Action, INV_TRIG);
const POWER_GROUP: GroupSpec = GroupSpec::new("x\u{00b2}", KeyKind::Action, POWERS);
const CONSTANT_GROUP: GroupSpec = GroupSpec::new("\u{03c0}", KeyKind::Action, CONSTANTS);
const VARIABLE_GROUP: GroupSpec = GroupSpec::new("x", KeyKind::Variable, VARIABLES);

pub(crate) const KEYS: &[KeySpec] = &[
    KeySpec::grouped(&DERIVATIVE_GROUP),
    KeySpec::grouped(&DIFFERENTIAL_GROUP),
    KeySpec::grouped(&SUM_GROUP),
    KeySpec::grouped(&PROD_GROUP),
    KeySpec::grouped(&TRIG_GROUP),
    KeySpec::grouped(&INV_TRIG_GROUP),
    KeySpec::grouped(&POWER_GROUP),
    KeySpec::grouped(&CONSTANT_GROUP),
    KeySpec::new("\u{221e}", KeyKind::Action, KeyAction::InsertMath("inf")),
    KeySpec::grouped(&VARIABLE_GROUP),
    KeySpec::future("lim"),
    KeySpec::future("\u{222b}"),
    KeySpec::future("\u{222c}"),
    KeySpec::future("\u{222e}"),
    KeySpec::future("\u{2207}"),
];

#[component]
pub fn CalculusKeys() -> Element {
    rsx! {
        div { class: "advanced-panel calculus-panel",
            KeyGrid { specs: KEYS }
        }
    }
}