//! Order of factors in the round-trip matrix, from left to right.
#[derive(Clone, Copy, Debug)]
pub enum Trip {
    Standing,
    Ring,
    SinglePass,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub index: usize,
    pub reverse: bool,
}

impl Trip {
    /// The reference and element count refer to enabled elements only.
    pub fn step(self, count: usize, reference: usize, position: usize) -> Option<Step> {
        if reference >= count {
            return None;
        }
        if matches!(self, Self::Standing) && count < 2 {
            return None;
        }
        if position <= reference {
            return Some(Step {
                index: reference - position,
                reverse: false,
            });
        }
        let offset = position - reference;
        let last = count - 1;
        match self {
            Self::SinglePass => None,
            Self::Ring if position < count => Some(Step {
                index: count - offset,
                reverse: false,
            }),
            Self::Standing if position < last.checked_mul(2)? => {
                // The end mirrors occur once. Only interior elements use
                // their reverse matrix on the increasing-index leg.
                if offset <= last {
                    Some(Step {
                        index: offset,
                        reverse: offset < last,
                    })
                } else {
                    Some(Step {
                        index: 2 * last - offset,
                        reverse: false,
                    })
                }
            }
            _ => None,
        }
    }
}
