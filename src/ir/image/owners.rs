//! Check the lifetime of a string independently of its bytes or its current
//! reference count. One owner is responsible for one release or transfer.
//! IR uses binding IDs here and bytecode uses local slot numbers.
use super::*;
use crate::ir::LoweringKind;
mod program;
pub(super) use program::verify;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Helper {
    Expression,
    Replace,
}

impl Helper {
    pub fn encode(kind: Option<LoweringKind>) -> Result<Option<Self>, &'static str> {
        Ok(match kind {
            None => None,
            Some(LoweringKind::OwnershipExpression) => Some(Self::Expression),
            Some(LoweringKind::OwnershipReplace) => Some(Self::Replace),
            _ => return Err("unsupported generated function"),
        })
    }

    pub fn kind(self) -> LoweringKind {
        match self {
            Self::Expression => LoweringKind::OwnershipExpression,
            Self::Replace => LoweringKind::OwnershipReplace,
        }
    }

    pub fn check(
        id: usize,
        name: &str,
        helper: Option<Self>,
        result: Option<ValueType>,
        params: &[ValueType],
    ) -> Result<(), &'static str> {
        let string = Scalar::String.into();
        match helper {
            None if !name.starts_with('$') => Ok(()),
            Some(kind) if name == format!("$ownership{id}") && result.is_some() => {
                if kind == Self::Replace && (params != [string, string] || result != Some(string)) {
                    return Err("invalid replacement signature");
                }
                Ok(())
            }
            _ => Err("invalid ownership helper"),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    Literal,
    Local(usize),
    // concat and calls that return a string produce one owned result.
    Fresh,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Owners {
    owned: HashSet<usize>,
    // A loan points directly at its owner. None denotes a literal or a
    // parameter whose caller keeps the storage alive for this entire call.
    loans: HashMap<usize, Option<usize>>,
    stack: Vec<Operand>,
    pending: Option<usize>,
}

impl Owners {
    pub fn parameter(&mut self, slot: usize, borrowed: bool) {
        if borrowed {
            self.loans.insert(slot, None);
        } else {
            self.owned.insert(slot);
        }
    }

    pub fn literal(&mut self) {
        self.stack.push(Operand::Literal);
    }

    pub fn read(&mut self, slot: usize) -> Result<(), &'static str> {
        if !self.owned.contains(&slot) && !self.loans.contains_key(&slot) {
            return Err("read of expired string");
        }
        self.stack.push(Operand::Local(slot));
        Ok(())
    }

    fn pop(&mut self) -> Result<Operand, &'static str> {
        self.stack.pop().ok_or("missing string operand")
    }

    pub fn inspect(&mut self) -> Result<(), &'static str> {
        if self.pop()? == Operand::Fresh {
            return Err("discarded owned string");
        }
        Ok(())
    }

    pub fn concat(&mut self) -> Result<(), &'static str> {
        self.inspect()?;
        self.inspect()?;
        self.stack.push(Operand::Fresh);
        Ok(())
    }

    pub fn bind(&mut self, slot: usize, borrowed: bool) -> Result<(), &'static str> {
        let operand = self.pop()?;
        if !self.stack.is_empty() || self.owned.contains(&slot) || self.pending.is_some() {
            return Err("overwrite of live string");
        }
        self.loans.remove(&slot);
        let owner = match operand {
            Operand::Fresh if borrowed => return Err("borrow of unbound allocation"),
            Operand::Fresh => {
                self.owned.insert(slot);
                return Ok(());
            }
            Operand::Literal => None,
            Operand::Local(s) if self.owned.contains(&s) => Some(s),
            Operand::Local(s) => *self.loans.get(&s).ok_or("invalid string loan")?,
        };
        self.loans.insert(slot, owner);
        if !borrowed {
            self.pending = Some(slot);
        }
        Ok(())
    }

    pub fn pending(&self) -> Option<usize> {
        self.pending
    }

    pub fn manage(&mut self, retain: bool) -> Result<(), &'static str> {
        let Operand::Local(slot) = self.pop()? else {
            return Err("expected a local string");
        };
        if !self.stack.is_empty() {
            return Err("unfinished string expression");
        }
        if retain {
            if self.pending.take() != Some(slot) || self.loans.remove(&slot).is_none() {
                return Err("unexpected string retain");
            }
            self.owned.insert(slot);
            Ok(())
        } else {
            self.consume(slot)
        }
    }

    fn has_expired_operand(&self) -> bool {
        self.stack.iter().any(|arg| match arg {
            Operand::Local(s) => !self.owned.contains(s) && !self.loans.contains_key(s),
            Operand::Literal | Operand::Fresh => false,
        })
    }

    fn consume(&mut self, slot: usize) -> Result<(), &'static str> {
        if !self.owned.remove(&slot) {
            return Err("string transfer or release without ownership");
        }
        self.loans.retain(|_, root| *root != Some(slot));
        // Earlier arguments can still be waiting for the enclosing call.
        if self.has_expired_operand() {
            return Err("string argument expired during evaluation");
        }
        Ok(())
    }

    fn transfer(&mut self) -> Result<(), &'static str> {
        match self.pop()? {
            Operand::Local(slot) => self.consume(slot),
            Operand::Fresh => Ok(()),
            Operand::Literal => Err("unretained string transfer"),
        }
    }

    pub fn call(
        &mut self,
        caller: Option<usize>,
        callee: usize,
        helper: Option<Helper>,
        strings: usize,
        result: bool,
    ) -> Result<(), &'static str> {
        // Helpers do not count toward source call depth. They may only call
        // later helpers, so every recursive cycle contains a source call.
        if helper.is_some() && caller.is_some_and(|id| id >= callee) {
            return Err("recursive ownership helper");
        }
        for _ in 0..strings {
            if helper == Some(Helper::Expression) {
                self.inspect()?;
            } else {
                self.transfer()?;
            }
        }
        if result {
            self.stack.push(Operand::Fresh);
        }
        Ok(())
    }

    pub fn finish(&mut self, returns_string: bool) -> Result<(), &'static str> {
        if returns_string {
            self.transfer()?;
        }
        if !self.owned.is_empty() || !self.stack.is_empty() || self.pending.is_some() {
            return Err("unreleased string at exit");
        }
        Ok(())
    }

    // Every incoming path owes exactly the same releases. Keep a loan only
    // if every path still points to the same owner.
    pub fn merge(&mut self, other: &Self) -> Result<bool, &'static str> {
        if self.owned != other.owned || self.stack != other.stack || self.pending != other.pending {
            return Err("inconsistent string ownership at join");
        }
        let before = self.loans.len();
        self.loans
            .retain(|slot, root| other.loans.get(slot) == Some(root));
        if self.has_expired_operand() {
            return Err("expired string at join");
        }
        Ok(before != self.loans.len())
    }
}
