//! Exposes the device functions and enabled extensions as native Codex tools.

use std::sync::Arc;
use std::sync::Mutex;

use codex_extension_api::ExtensionData;
use codex_extension_api::ExtensionRegistryBuilder;
use codex_extension_api::FunctionCallError;
use codex_extension_api::JsonToolOutput;
use codex_extension_api::ResponsesApiTool;
use codex_extension_api::ToolCall;
use codex_extension_api::ToolContributor;
use codex_extension_api::ToolExecutor;
use codex_extension_api::ToolExecutorFuture;
use codex_extension_api::ToolName;
use codex_extension_api::ToolOutput;
use codex_extension_api::ToolSpec;
use codex_extension_api::parse_tool_input_schema;
use serde_json::Value;
use serde_json::json;

use crate::device;
use crate::extensions;
use crate::extensions::Extension;

pub fn install<C: Send + Sync + 'static>(registry: &mut ExtensionRegistryBuilder<C>) {
    registry.tool_contributor(Arc::new(ModexTools));
}

struct ModexTools;

impl ToolContributor for ModexTools {
    fn tools(
        &self,
        _session_store: &ExtensionData,
        _thread_store: &ExtensionData,
    ) -> Vec<Arc<dyn ToolExecutor>> {
        let mut tools: Vec<Arc<dyn ToolExecutor>> = Vec::new();
        for (name, description, fields) in BUILT_IN {
            tools.push(Arc::new(Tool {
                name: (*name).to_string(),
                description: (*description).to_string(),
                fields,
                extension: None,
            }));
        }
        for extension in extensions::load_enabled() {
            let name = format!("ext_{}", extension.file.replace('-', "_"));
            tools.push(Arc::new(Tool {
                name,
                description: format!("{}: {}", extension.name, extension.description),
                fields: &["args_json"],
                extension: Some(Mutex::new(extension)),
            }));
        }
        tools
    }
}

pub const BUILT_IN: &[(&str, &str, &[&str])] = &[
    ("dibs_battery", "Battery status of this device.", &[]),
    ("dibs_thermal", "Battery temperature of this device.", &[]),
    ("dibs_sys_info", "Kernel, memory and disk usage.", &[]),
    (
        "dibs_notify",
        "Show a notification on this device.",
        &["title", "content"],
    ),
    ("dibs_speak", "Say a short text aloud on this device.", &["text"]),
];

struct Tool {
    name: String,
    description: String,
    fields: &'static [&'static str],
    extension: Option<Mutex<Extension>>,
}

impl Tool {
    fn run(&self, arguments: &str) -> Result<String, String> {
        if let Some(extension) = &self.extension {
            let extension = extension.lock().map_err(|err| err.to_string())?;
            let args: Value = serde_json::from_str(arguments).map_err(|err| err.to_string())?;
            return extension.call(args["args_json"].as_str().unwrap_or("{}"));
        }
        let args: Value = serde_json::from_str(arguments).map_err(|err| err.to_string())?;
        let field = |name: &str| args[name].as_str().unwrap_or_default();
        match self.name.as_str() {
            "dibs_battery" => device::battery(),
            "dibs_thermal" => device::thermal(),
            "dibs_sys_info" => device::system(),
            "dibs_notify" => device::notify(field("title"), field("content")),
            "dibs_speak" => device::speak(field("text")),
            other => Err(format!("unknown tool {other}")),
        }
    }
}

impl ToolExecutor for Tool {
    fn tool_name(&self) -> ToolName {
        ToolName::plain(self.name.clone())
    }

    fn spec(&self) -> ToolSpec {
        let properties: serde_json::Map<String, Value> = self
            .fields
            .iter()
            .map(|field| ((*field).to_string(), json!({"type": "string"})))
            .collect();
        let schema = json!({
            "type": "object",
            "properties": properties,
            "required": self.fields,
            "additionalProperties": false,
        });
        ToolSpec::Function(ResponsesApiTool {
            name: self.name.clone(),
            description: self.description.clone(),
            strict: false,
            parameters: parse_tool_input_schema(&schema).unwrap_or_default(),
            output_schema: None,
            defer_loading: None,
        })
    }

    fn handle<'a>(&'a self, call: ToolCall<'a>) -> ToolExecutorFuture<'a> {
        Box::pin(async move {
            let (text, success) = match self.run(call.function_arguments()?) {
                Ok(text) => (text, true),
                Err(text) => (text, false),
            };
            let output: Box<dyn ToolOutput> = Box::new(JsonToolOutput::with_success(
                json!({ "output": text }),
                Some(success),
            ));
            Ok::<_, FunctionCallError>(output)
        })
    }
}
