//! The documents a view showed, by their addresses: what the user goes back and forward through. Nothing of a document is kept
//! but its address: what was posted for one is not sent again.

/// Of an address of 32 KB at most each.
const MOST: usize = 64;

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub address: String,
    /// The application itself took the view there, on this machine or the local network.
    pub home: bool,
}

/// Where a document on its way goes in the list.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Into {
    /// After the one there; what came after that one is forgotten.
    Next,
    /// In the place of the one there, which nobody saw or which said so.
    Same,
    /// It is there already: this one again.
    Again(usize),
}

#[derive(Default)]
pub struct Steps {
    list: Vec<Step>,
    at: usize,
}

impl Steps {
    pub fn came(&mut self, into: Into, step: Step) {
        match into {
            Into::Again(at) if at < self.list.len() => (self.at, self.list[at]) = (at, step),
            Into::Same if !self.list.is_empty() => self.list[self.at] = step,
            _ => {
                self.list.truncate(self.at + 1);
                self.list.push(step);
                if self.list.len() > MOST {
                    self.list.remove(0);
                }
                self.at = self.list.len() - 1;
            }
        }
    }

    /// The document there has another address.
    pub fn readdressed(&mut self, address: &str) {
        if let Some(step) = self.list.get_mut(self.at) {
            step.address = address.to_owned();
        }
    }

    /// How many are before the one there, and after it.
    pub fn around(&self) -> (i32, i32) {
        (self.at as i32, self.list.len().saturating_sub(self.at + 1) as i32)
    }

    /// How far from the one there a document goes that is one of them already.
    pub fn to(&self, into: Into) -> i32 {
        if let Into::Again(at) = into { at as i32 - self.at as i32 } else { 0 }
    }

    /// The one so many steps from the one there; 0: that one.
    pub fn by(&self, count: i32) -> Option<(Into, Step)> {
        let at = usize::try_from(i64::try_from(self.at).ok()? + i64::from(count)).ok()?;
        self.list.get(at).map(|step| (Into::Again(at), step.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(n: usize) -> Step {
        Step { address: format!("https://a/{n}"), home: false }
    }

    fn at(steps: &Steps, count: i32) -> Option<String> {
        steps.by(count).map(|(_, s)| s.address.replace("https://a/", ""))
    }

    #[test]
    fn back_forward_and_another_way() {
        let mut steps = Steps::default();
        assert!(steps.by(0).is_none() && steps.by(-1).is_none() && steps.by(1).is_none());
        for n in 1..=3 {
            steps.came(Into::Next, step(n));
        }
        assert_eq!((at(&steps, -1), at(&steps, 1), at(&steps, -3)), (Some("2".into()), None, None));
        let (back, two) = steps.by(-1).unwrap();
        assert_eq!((steps.around(), steps.to(back), steps.to(Into::Next)), ((2, 0), -1, 0));
        steps.came(back, two);
        assert_eq!((steps.around(), Steps::default().around()), ((1, 1), (0, 0)));
        assert_eq!((at(&steps, -1), at(&steps, 0), at(&steps, 1)), (Some("1".into()), Some("2".into()), Some("3".into())));
        steps.readdressed("https://a/2b");
        steps.came(Into::Next, step(4));
        assert_eq!((at(&steps, -1), at(&steps, 0), at(&steps, 1)), (Some("2b".into()), Some("4".into()), None));
        steps.came(Into::Same, step(5));
        assert_eq!((at(&steps, -1), at(&steps, 0), at(&steps, 1)), (Some("2b".into()), Some("5".into()), None));
        assert!(steps.by(i32::MIN).is_none() && steps.by(i32::MAX).is_none());
    }

    #[test]
    fn it_has_an_end() {
        let mut steps = Steps::default();
        steps.came(Into::Same, step(0));
        for n in 1..1000 {
            steps.came(Into::Next, step(n));
        }
        assert_eq!(
            (steps.list.len(), at(&steps, 0), at(&steps, 1 - MOST as i32)),
            (MOST, Some("999".into()), Some("936".into()))
        );
        // (A place that is no more is the next one.)
        steps.came(Into::Again(MOST), step(7));
        assert_eq!(at(&steps, 0), Some("7".into()));
    }
}
