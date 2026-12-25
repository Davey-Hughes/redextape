//! `type pair = int * int`: which order a group's abbreviations resolve in, and how large each may grow.
//!
//! The checker reads rxML's `Stmt::TypeAlias`es as they come and copies each one's type at every use without
//! pricing it, so both questions are settled here. **AN ABBREVIATION IS PRICED BEFORE ANYTHING COPIES IT**:
//! `type t1 = t0 * t0 type t2 = t1 * t1 …` is short to write and doubles at each step.

use std::collections::{HashMap, VecDeque};

use super::parser::type_too_deep;
use crate::ast::{Stmt, TypeExpr, TypeExprKind};
use crate::diagnostic::Diagnostic;
use crate::parser::MAX_PARSE_DEPTH;
use crate::span::Span;
use crate::ty::MAX_INSTANTIATION_WORK;

/// The nodes all of a program's uses may copy between them.
const MAX_USED_NODES: usize = 16 * MAX_INSTANTIATION_WORK;

/// How many names a cycle's message spells before it stops at `…`.
const MAX_CYCLE_NAMES: usize = 8;

/// One `name = target` of a `type … and …` group, and the declared type names its target mentions.
pub(super) struct Abbreviation {
    pub name: String,
    pub name_span: Span,
    pub target: TypeExpr,
    pub mentions: Vec<(String, Span)>,
    /// From the `type` or `and` keyword to the end of `target`.
    pub span: Span,
}

/// A type written out in full: its levels, one arrow per parameter, and its nodes.
#[derive(Clone, Copy)]
pub(super) struct Size {
    pub depth: usize,
    nodes: usize,
}

impl Size {
    /// A name that stands for itself.
    pub(super) const ONE: Size = Size { depth: 1, nodes: 1 };

    /// One node over `parts`.
    fn over(parts: impl Iterator<Item = Size>) -> Size {
        let below = parts.fold(Size { depth: 0, nodes: 0 }, |a, b| Size {
            depth: a.depth.max(b.depth),
            nodes: a.nodes.saturating_add(b.nodes),
        });
        Size { depth: below.depth + 1, nodes: below.nodes.saturating_add(1) }
    }
}

/// The abbreviations declared so far, by size, and what their uses may still copy.
pub(super) struct Abbreviations {
    sizes: HashMap<String, Size>,
    /// `None` once a use has gone past it, which is reported once.
    nodes_left: Option<usize>,
}

impl Default for Abbreviations {
    fn default() -> Self {
        Abbreviations { sizes: HashMap::new(), nodes_left: Some(MAX_USED_NODES) }
    }
}

impl Abbreviations {
    /// `group` as `Stmt::TypeAlias`es, each after those it mentions. A variant or a record in the same
    /// group is no step of a cycle, as its constructors stand between the type and itself, so `mentions` of
    /// one are not followed. A refused abbreviation keeps its name, so that its uses still name a type.
    pub(super) fn declare(&mut self, mut group: Vec<Abbreviation>, diags: &mut Vec<Diagnostic>) -> Vec<Stmt> {
        let at: HashMap<&str, usize> = group.iter().enumerate().map(|(i, a)| (a.name.as_str(), i)).collect();
        let edges: Vec<Vec<usize>> = group
            .iter()
            .map(|a| a.mentions.iter().filter_map(|(name, _)| at.get(name.as_str()).copied()).collect())
            .collect();
        drop(at);
        let mut order = Vec::with_capacity(group.len());
        for members in crate::desugar::strongly_connected(&edges) {
            if let Some(cycle) = cycle_from_first(&edges, &members) {
                diags.push(stands_for_itself(&group, &cycle));
                for &i in &members {
                    group[i].target.refuse(Vec::new());
                }
            }
            for &i in &members {
                let a = &mut group[i];
                let mut size = self.price_whole(&mut a.target, diags);
                if size.nodes > MAX_INSTANTIATION_WORK {
                    diags.push(too_large(&a.name, a.name_span));
                    a.target.refuse(Vec::new());
                    size = Size::ONE;
                }
                self.sizes.insert(a.name.clone(), size);
            }
            order.extend(members);
        }
        let mut group: Vec<Option<Abbreviation>> = group.into_iter().map(Some).collect();
        order
            .into_iter()
            .filter_map(|i| group[i].take())
            .map(|Abbreviation { name, name_span, target, span, .. }| Stmt::TypeAlias { name, name_span, target, span })
            .collect()
    }

    /// `price`, and past the parser's depth limit the whole of `ty` is reported and refused.
    pub(super) fn price_whole(&mut self, ty: &mut TypeExpr, diags: &mut Vec<Diagnostic>) -> Size {
        let size = self.price(ty, diags);
        if size.depth <= MAX_PARSE_DEPTH as usize {
            return size;
        }
        diags.push(type_too_deep(ty.span));
        ty.refuse(Vec::new());
        Size::ONE
    }

    /// The size of `ty` with each abbreviation in it written out, whose nodes it takes from what uses may
    /// copy. Past that the use is refused, and reported the first time. Recursive over the written type,
    /// which the parser's `MAX_PARSE_DEPTH` bounds.
    pub(super) fn price(&mut self, ty: &mut TypeExpr, diags: &mut Vec<Diagnostic>) -> Size {
        match &mut ty.kind {
            TypeExprKind::Infer | TypeExprKind::Refused { .. } => Size::ONE,
            TypeExprKind::Named { name, name_span, args } if args.is_empty() => {
                let Some(&size) = self.sizes.get(name) else { return Size::ONE };
                let left = self.nodes_left.and_then(|left| left.checked_sub(size.nodes));
                if left.is_some() {
                    self.nodes_left = left;
                    return size;
                }
                if self.nodes_left.take().is_some() {
                    diags.push(too_large(name, *name_span));
                }
                ty.refuse(Vec::new());
                Size::ONE
            }
            TypeExprKind::Named { args: parts, .. } | TypeExprKind::Tuple(parts) => {
                Size::over(parts.iter_mut().map(|part| self.price(part, diags)))
            }
            // `a -> b -> r` nests its result once per parameter, in either currying mode.
            TypeExprKind::Fun { params, ret } => {
                let ret = self.price(ret, diags);
                params.iter_mut().rev().fold(ret, |ret, param| {
                    let param = self.price(param, diags);
                    Size::over([param, ret].into_iter())
                })
            }
        }
    }
}

/// The shortest way from the first of `members`, one strongly connected component of `edges`, back to
/// itself, the first member at both ends. `None` for a lone member that does not mention itself.
fn cycle_from_first(edges: &[Vec<usize>], members: &[usize]) -> Option<Vec<usize>> {
    let &first = members.first()?;
    if members.len() == 1 && !edges[first].contains(&first) {
        return None;
    }
    // Each member reached, with the one that reached it.
    let mut from: HashMap<usize, usize> = HashMap::new();
    let mut work = VecDeque::from([first]);
    while let Some(i) = work.pop_front() {
        for &next in &edges[i] {
            if next == first {
                let mut path = vec![first, i];
                while path[path.len() - 1] != first {
                    path.push(from[&path[path.len() - 1]]);
                }
                path.reverse();
                return Some(path);
            }
            // Outside the component nothing leads back.
            if members.binary_search(&next).is_ok() && !from.contains_key(&next) {
                from.insert(next, i);
                work.push_back(next);
            }
        }
    }
    None
}

fn stands_for_itself(group: &[Abbreviation], cycle: &[usize]) -> Diagnostic {
    let first = &group[cycle[0]];
    let mut path: Vec<String> = cycle.iter().take(MAX_CYCLE_NAMES).map(|&i| format!("`{}`", group[i].name)).collect();
    if cycle.len() > MAX_CYCLE_NAMES {
        path.push("…".to_string());
    }
    let message = format!("the type abbreviation `{}` stands for itself: {}", first.name, path.join(" → "));
    Diagnostic::error(first.name_span, message)
}

fn too_large(name: &str, at: Span) -> Diagnostic {
    Diagnostic::error(at, format!("the type abbreviation `{name}` exceeds the type expansion limit"))
}
