use crate::{Error, Moment, Project, Result};
pub use plannercraft_mpp::MppDocument;
use plannercraft_mspdi::{
    self as xml,
    write::{self, Computed, OrderProfile, WriteOptions},
};
pub use plannercraft_mspdi::{MspdiDocument, write::Written};

/// Both templates and projects use the same binary reader; retain source diagnostics.
pub fn read_mpp(bytes: &[u8], name: &str, now: Moment) -> Result<MppDocument> {
    Ok(plannercraft_mpp::read(
        bytes,
        &plannercraft_mpp::ReadOptions::new(name.into(), now),
    )?)
}

pub fn read_mspdi(bytes: &[u8], now: Moment) -> Result<MspdiDocument> {
    let mut options = xml::ReadOptions::new(now);
    options.keep_extras = true;
    Ok(xml::read(bytes, &options)?)
}

/// Preserve extension elements using MS Project's observed ordering. Inspect diagnostics
/// for elements that cannot be emitted. Use `MspdiSchema::write` for strict SDK ordering.
pub fn write_mspdi(project: &Project) -> Written {
    write::write(
        project,
        Computed::Schedule(&crate::core::schedule(project)),
        &WriteOptions::default(),
    )
}

/// Re-emit recorded fields rather than recomputing a document that has not been edited.
pub fn round_trip_mspdi(doc: &MspdiDocument) -> Written {
    write::write(
        &doc.project,
        Computed::Recorded(&doc.recorded),
        &WriteOptions::default(),
    )
}

/// Compile a trusted, application-supplied Project SDK XSD once. Do not accept a
/// replacement schema from the same upload as the project being verified.
pub struct MspdiSchema {
    validator: uppsala::XsdValidator,
    project_alias: Option<uppsala::XsdValidator>,
}

const PROJECT_NS: &str = "http://schemas.microsoft.com/project";
const SDK_NS: &str = "http://schemas.microsoft.com/project/2007";

fn compile(xsd: &str) -> Result<uppsala::XsdValidator> {
    let schema = uppsala::parse(xsd).map_err(|e| Error::Schema(e.to_string()))?;
    uppsala::XsdValidator::from_schema(&schema).map_err(|e| Error::Schema(e.to_string()))
}

impl MspdiSchema {
    pub fn new(xsd: &str) -> Result<Self> {
        // Project uses /project but the pj15 SDK declares /project/2007. Alias the
        // schema, not the uploaded XML: comments, prefixes and Extras stay intact.
        let xsd = xsd.trim_start_matches('\u{feff}');
        let validator = compile(xsd)?;
        let project_alias = xsd
            .contains(SDK_NS)
            .then(|| compile(&xsd.replace(SDK_NS, PROJECT_NS)))
            .transpose()?;
        Ok(Self {
            validator,
            project_alias,
        })
    }

    fn validate(&self, bytes: &[u8]) -> Result<()> {
        let text = std::str::from_utf8(bytes).map_err(|_| Error::Schema("expected UTF-8 MSPDI".into()))?;
        let doc = uppsala::parse(text.trim_start_matches('\u{feff}')).map_err(|e| Error::Schema(e.to_string()))?;
        let namespace = doc
            .document_element()
            .and_then(|id| doc.element(id))
            .and_then(|root| root.name.namespace_uri.as_deref());
        let validator = match (&self.project_alias, namespace) {
            (Some(alias), Some(PROJECT_NS)) => alias,
            _ => &self.validator,
        };
        if let Some(error) = validator.validate(&doc).first() {
            return Err(Error::Schema(error.to_string()));
        }
        Ok(())
    }

    pub fn read(&self, bytes: &[u8], now: Moment) -> Result<MspdiDocument> {
        // Apply the streaming reader's depth, size and element limits before building a DOM.
        let doc = read_mspdi(bytes, now)?;
        self.validate(bytes)?;
        Ok(doc)
    }

    pub fn write(&self, project: &Project) -> Result<Written> {
        let options = WriteOptions {
            profile: OrderProfile::Strict,
            ..Default::default()
        };
        let output = write::write(project, Computed::Schedule(&crate::core::schedule(project)), &options);
        self.validate(&output.xml)?;
        Ok(output)
    }

    /// Validate the extension-preserving output as-is. Unsupported extensions
    /// cause a schema error rather than disappearing in strict writer mode.
    pub fn round_trip(&self, doc: &MspdiDocument) -> Result<Written> {
        let output = round_trip_mspdi(doc);
        self.validate(&output.xml)?;
        Ok(output)
    }
}
