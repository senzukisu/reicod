//! Layout of split panes: a tree of rows and columns. Generic over the pane
//! handle so it can be tested without a UI.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitAxis {
    /// Panes side by side.
    Horizontal,
    /// Panes stacked top to bottom.
    Vertical,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Member<T> {
    Pane(T),
    Split {
        axis: SplitAxis,
        members: Vec<Member<T>>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct PaneGroup<T> {
    root: Member<T>,
}

impl<T: Clone + PartialEq> PaneGroup<T> {
    pub fn new(pane: T) -> Self {
        Self {
            root: Member::Pane(pane),
        }
    }

    pub fn root(&self) -> &Member<T> {
        &self.root
    }

    /// Panes in reading order.
    pub fn panes(&self) -> Vec<T> {
        fn collect<T: Clone>(member: &Member<T>, out: &mut Vec<T>) {
            match member {
                Member::Pane(pane) => out.push(pane.clone()),
                Member::Split { members, .. } => members.iter().for_each(|m| collect(m, out)),
            }
        }
        let mut out = Vec::new();
        collect(&self.root, &mut out);
        out
    }

    /// Puts `new` next to `old`. Returns false if `old` isn't in the group.
    pub fn split(&mut self, old: &T, new: T, axis: SplitAxis) -> bool {
        fn split<T: Clone + PartialEq>(
            member: &mut Member<T>,
            old: &T,
            new: &T,
            axis: SplitAxis,
        ) -> bool {
            match member {
                Member::Pane(pane) if pane == old => {
                    *member = Member::Split {
                        axis,
                        members: vec![Member::Pane(old.clone()), Member::Pane(new.clone())],
                    };
                    true
                }
                Member::Pane(_) => false,
                Member::Split {
                    axis: own_axis,
                    members,
                } => {
                    // same direction: add a sibling instead of nesting
                    if *own_axis == axis {
                        if let Some(ix) =
                            members.iter().position(|m| m == &Member::Pane(old.clone()))
                        {
                            members.insert(ix + 1, Member::Pane(new.clone()));
                            return true;
                        }
                    }
                    members.iter_mut().any(|m| split(m, old, new, axis))
                }
            }
        }
        split(&mut self.root, old, &new, axis)
    }

    /// Removes a pane, collapsing splits left with one member. The last pane stays.
    pub fn remove(&mut self, pane: &T) -> bool {
        fn remove<T: Clone + PartialEq>(member: &mut Member<T>, pane: &T) -> bool {
            let Member::Split { members, .. } = member else {
                return false;
            };
            let removed = if let Some(ix) = members
                .iter()
                .position(|m| m == &Member::Pane(pane.clone()))
            {
                members.remove(ix);
                true
            } else {
                members.iter_mut().any(|m| remove(m, pane))
            };
            if removed && members.len() == 1 {
                *member = members.pop().unwrap();
            }
            removed
        }
        remove(&mut self.root, pane)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Member::{Pane, Split};
    use SplitAxis::{Horizontal, Vertical};

    #[test]
    fn splits_and_flattens_same_axis() {
        let mut group = PaneGroup::new(1);
        assert!(group.split(&1, 2, Horizontal));
        assert!(group.split(&2, 3, Horizontal));
        assert_eq!(
            group.root(),
            &Split {
                axis: Horizontal,
                members: vec![Pane(1), Pane(2), Pane(3)]
            }
        );

        assert!(group.split(&2, 4, Vertical));
        assert_eq!(
            group.root(),
            &Split {
                axis: Horizontal,
                members: vec![
                    Pane(1),
                    Split {
                        axis: Vertical,
                        members: vec![Pane(2), Pane(4)]
                    },
                    Pane(3)
                ],
            }
        );
        assert_eq!(group.panes(), vec![1, 2, 4, 3]);
        assert!(!group.split(&9, 5, Vertical));
    }

    #[test]
    fn remove_collapses_single_member_splits() {
        let mut group = PaneGroup::new(1);
        group.split(&1, 2, Horizontal);
        group.split(&2, 3, Vertical);
        assert!(group.remove(&3));
        assert_eq!(
            group.root(),
            &Split {
                axis: Horizontal,
                members: vec![Pane(1), Pane(2)]
            }
        );
        assert!(group.remove(&1));
        assert_eq!(group.root(), &Pane(2));
        assert!(!group.remove(&2), "the last pane stays");
    }
}
