//! The catalog and minibuffer resolve the same invocation without reading files.
use super::{PackageError, PackageForm, PackagePhase, PackageRegistry, ToolInvocation};

#[derive(Debug)]
pub enum ToolRequest {
    Reload,
    Form(PackageForm),
    Invoke(ToolInvocation),
}

impl PackageRegistry {
    pub fn request(&self, command: &str) -> Option<Result<ToolRequest, PackageError>> {
        let name = command.split_whitespace().next()?;
        if !name.eq_ignore_ascii_case("midi.tool")
            && !name.eq_ignore_ascii_case("midi.tools.reload")
        {
            return None;
        }
        Some(self.resolve(command, name.eq_ignore_ascii_case("midi.tools.reload")))
    }

    fn resolve(&self, command: &str, reload: bool) -> Result<ToolRequest, PackageError> {
        let mut parts =
            crate::actions::tokenize(command).map_err(|e| request_error(None, "command", e))?;
        if reload {
            return if parts.len() == 1 {
                Ok(ToolRequest::Reload)
            } else {
                Err(request_error(None, "command", "Usage: midi.tools.reload"))
            };
        }
        if parts.len() < 2 {
            return Err(request_error(
                None,
                "id",
                "Usage: midi.tool <id> [values...]",
            ));
        }
        let id = parts.remove(1);
        let package = self.get(&id).ok_or_else(|| {
            request_error(
                Some(&id),
                "id",
                "Unregistered tool; use midi.tools.reload",
            )
        })?;
        if parts.len() == 1 && !package.descriptor.parameters.is_empty() {
            return Ok(ToolRequest::Form(
                self.form(&id).expect("registered package"),
            ));
        }
        package.invoke(&parts[1..]).map(ToolRequest::Invoke)
    }
}

fn request_error(id: Option<&str>, field: &str, message: impl ToString) -> PackageError {
    PackageError {
        phase: PackagePhase::Arguments,
        path: "<registry>".into(),
        id: id.map(str::to_owned),
        field: Some(field.into()),
        message: message.to_string(),
    }
}
