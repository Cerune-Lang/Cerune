//! The generated function writes "[", the conditional separator, one
//! element, "]" and a newline. Both loaders check the same output sites.
use super::{Program, Scalar, Statement, StatementKind as S, ValueType, owners::Helper};
use crate::ir::{LoweringKind, ReturnType};

type Check<T = ()> = Result<T, &'static str>;

pub(super) struct Sequence {
    element: Option<Scalar>,
    next: u8,
}

impl Sequence {
    pub(super) fn new(parameter: Option<ValueType>) -> Check<Self> {
        Ok(Self {
            element: parameter.map(ValueType::element).transpose()?,
            next: 0,
        })
    }

    pub(super) fn write(&mut self, ty: Scalar, quoted: bool) -> Check {
        let element = self.element.ok_or("fragment outside array display")?;
        let expected = match self.next {
            0 | 1 | 3 => (Scalar::String, false),
            2 => (element, element == Scalar::String),
            _ => return Err("unexpected display fragment"),
        };
        if (ty, quoted) != expected {
            return Err("incorrect display fragment type or quoting");
        }
        self.next += 1;
        Ok(())
    }

    pub(super) fn print(&mut self, ty: Scalar) -> Check {
        if self.element.is_some() {
            if self.next != 4 || ty != Scalar::String {
                return Err("unexpected newline in array display");
            }
            self.next += 1;
        }
        Ok(())
    }

    pub(super) fn finish(&self) -> Check {
        if self.element.is_some() && self.next != 5 {
            return Err("incomplete array display");
        }
        Ok(())
    }
}

pub(super) fn verify(program: &Program, version: u16) -> Check {
    for f in &program.function_definitions {
        let display = f.lowering == Some(LoweringKind::AggregateDisplay);
        let parameter = if display {
            if version < 17 {
                return Err("array display requires format 17");
            }
            let [p] = f.parameters.as_slice() else {
                return Err("invalid display parameter");
            };
            if f.return_type != ReturnType::Void {
                return Err("invalid display return type");
            }
            let ty = ValueType::from_ir(&p.ty)?;
            Helper::check(f.id.0, &f.name, Some(Helper::Display), None, &[ty])?;
            Some(ty)
        } else {
            None
        };
        body(&f.body, parameter)?;
    }
    body(&program.statements, None)
}

fn body(stmts: &[Statement], parameter: Option<ValueType>) -> Check {
    let mut seq = Sequence::new(parameter)?;
    let mut result = Ok(());
    crate::ir::visit_body(stmts, &mut |_| {}, &mut |s| {
        if result.is_err() {
            return;
        }
        result = match &s.kind {
            S::Write { value, quoted } => {
                Scalar::from_ir(&value.ty).and_then(|ty| seq.write(ty, *quoted))
            }
            S::Print { value } if parameter.is_some() => {
                Scalar::from_ir(&value.ty).and_then(|ty| seq.print(ty))
            }
            S::Call { .. } | S::Break | S::Continue if parameter.is_some() => {
                Err("unexpected transfer during display")
            }
            S::Return { .. }
                if parameter.is_some() && stmts.last().is_none_or(|last| last.id != s.id) =>
            {
                Err("early return from display")
            }
            _ => Ok(()),
        };
    });
    result?;
    seq.finish()
}
