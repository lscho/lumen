use std::time::Duration;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde_json::{Value, json};

/// ureq 默认的 10 MiB 响应体上限不足以承载 4K `b64_json` 大图，放宽到 256 MiB。
const MAX_RESPONSE_BODY: u64 = 256 * 1024 * 1024;

/// 图像请求的任务类型：普通生图或 Nano Banana 3 智能分层拆解。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ImageTask {
    #[default]
    Generate,
    /// 整图拆层：Layer 0 为补全遮挡后的背景底图，后续图层为透明 RGBA 前景。
    DecomposeScene,
    /// 单层前景二次细拆：对透明前景层继续拆分，只返回透明 RGBA 子素材图层。
    DecomposeForeground,
}

impl ImageTask {
    pub fn is_decompose(self) -> bool {
        !matches!(self, Self::Generate)
    }
}

#[derive(Debug, Clone)]
pub struct ImageRequest {
    pub base_url: String,
    pub api_key: String,
    pub protocol: String,
    pub model: String,
    pub prompt: String,
    pub quantity: usize,
    /// 拆层任务忽略 `quantity`，固定发送单次请求并收集返回的全部图层。
    pub task: ImageTask,
    pub size: String,
    /// 画面比例（如 `"16:9"` 或 `"auto"`），Gemini 原生协议映射为 `imageConfig.aspectRatio`。
    pub aspect_ratio: String,
    /// 分辨率粒度（如 `"1K"`、`"2K"`、`"4K"`、`"8K"`），Gemini 原生协议映射为 `imageConfig.imageSize`。
    pub image_size: String,
    pub quality: Option<String>,
    pub output_format: Option<String>,
    pub reference_png: Option<Vec<u8>>,
    pub reference_mime_type: Option<String>,
    pub reference_filename: Option<String>,
    pub reference_images: Vec<ReferenceImage>,
    /// OpenAI-compatible image edits accept a transparent PNG mask. Transparent pixels are
    /// regenerated and opaque pixels are preserved.
    pub mask_png: Option<Vec<u8>>,
}

#[derive(Debug, Clone)]
pub struct ReferenceImage {
    pub bytes: Vec<u8>,
    pub mime_type: String,
    pub filename: String,
}

#[derive(Debug, Clone)]
pub struct ImageResult {
    pub bytes: Vec<u8>,
    pub mime_type: String,
}

pub fn generate(request: ImageRequest) -> Result<Vec<ImageResult>, String> {
    // 官方建议复杂图层拆解预留 300 秒以上超时；普通生图保持 180 秒不变。
    let timeout_secs = if request.task.is_decompose() {
        360
    } else {
        180
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(timeout_secs)))
        .input_buffer_size(512 * 1024)
        .build()
        .into();
    let protocol = request.protocol.to_ascii_lowercase();
    if request.task.is_decompose() && request.mask_png.is_some() {
        return Err("智能分层不支持蒙版输入".into());
    }
    if protocol.contains("gemini") {
        if request.mask_png.is_some() {
            return Err("当前 Gemini 接口不支持局部蒙版重绘".into());
        }
        generate_gemini(&agent, request)
    } else if request.task.is_decompose()
        || request.mask_png.is_some()
        || request.reference_png.is_some()
        || !request.reference_images.is_empty()
    {
        generate_openai_edit(&agent, request)
    } else {
        generate_openai_generation(&agent, request)
    }
}

/// 拉取 OpenAI 兼容接口的模型列表，只保留 `gpt-image` 系列生图模型并去重。
pub fn fetch_openai_image_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
    let base_url = base_url.trim();
    let api_key = api_key.trim();
    if base_url.is_empty() {
        return Err("请填写接口地址".into());
    }
    if api_key.is_empty() {
        return Err("请填写 API Key".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    let endpoint = join_endpoint(base_url, "models");
    let mut response = agent
        .get(&endpoint)
        .header("Authorization", format!("Bearer {api_key}"))
        .header("Accept", "application/json")
        .call()
        .map_err(|error| format_http_error(&endpoint, error))?;
    let payload = read_body_json(
        response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BODY)
            .reader(),
        "无法解析模型列表返回值",
    )?;
    parse_openai_image_models(&payload)
}

fn parse_openai_image_models(payload: &Value) -> Result<Vec<String>, String> {
    let entries = payload
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            payload
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(|message| format!("模型接口错误：{message}"))
                .unwrap_or_else(|| "模型接口返回中没有 data 数组".to_string())
        })?;
    let mut models: Vec<String> = Vec::new();
    for entry in entries {
        let Some(id) = entry
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
        else {
            continue;
        };
        if is_gpt_image_model(id) && !models.iter().any(|model| model == id) {
            models.push(id.to_string());
        }
    }
    Ok(models)
}

fn is_gpt_image_model(model: &str) -> bool {
    model.to_ascii_lowercase().contains("gpt-image")
}

pub fn test_connection(
    base_url: &str,
    api_key: &str,
    protocol: &str,
    model: &str,
) -> Result<(), String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(20)))
        .build()
        .into();
    if protocol.to_ascii_lowercase().contains("gemini") {
        let endpoint = format!(
            "{}/v1beta/models/{model}?key={api_key}",
            base_url.trim_end_matches('/')
        );
        agent
            .get(&endpoint)
            .call()
            .map(|_| ())
            .map_err(|error| format_http_error(&endpoint, error))
    } else {
        let endpoint = join_endpoint(base_url, "models");
        agent
            .get(&endpoint)
            .header("Authorization", format!("Bearer {api_key}"))
            .call()
            .map(|_| ())
            .map_err(|error| format_http_error(&endpoint, error))
    }
}

fn generate_openai_generation(
    agent: &ureq::Agent,
    request: ImageRequest,
) -> Result<Vec<ImageResult>, String> {
    let endpoint = join_endpoint(&request.base_url, "images/generations");
    let mut body = json!({
        "model": &request.model,
        "prompt": &request.prompt,
        "n": request.quantity.clamp(1, 10),
        "size": normalize_size(&request.size),
        "response_format": "b64_json"
    });
    if let Some(quality) = request.quality {
        body["quality"] = Value::String(quality);
    }
    if let Some(output_format) = request.output_format {
        body["output_format"] = Value::String(output_format);
    }
    let mut response = agent
        .post(&endpoint)
        .header("Authorization", format!("Bearer {}", request.api_key))
        .header("Content-Type", "application/json")
        .send_json(body)
        .map_err(|error| format_http_error(&endpoint, error))?;
    let payload = read_body_json(
        response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BODY)
            .reader(),
        "无法解析图片接口返回值",
    )?;
    parse_openai_images(agent, payload)
}

fn generate_openai_edit(
    agent: &ureq::Agent,
    request: ImageRequest,
) -> Result<Vec<ImageResult>, String> {
    let endpoint = join_endpoint(&request.base_url, "images/edits");
    let boundary = format!("----LumenForm{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::new();
    push_field(&mut body, &boundary, "model", &request.model);
    push_field(&mut body, &boundary, "prompt", &request.prompt);
    let edit_quantity = if request.task.is_decompose() {
        1
    } else {
        request.quantity.clamp(1, 10)
    };
    push_field(&mut body, &boundary, "n", &edit_quantity.to_string());
    push_field(&mut body, &boundary, "size", &normalize_size(&request.size));
    if let Some(quality) = request.quality.as_deref() {
        push_field(&mut body, &boundary, "quality", quality);
    }
    if let Some(output_format) = request.output_format.as_deref() {
        push_field(&mut body, &boundary, "output_format", output_format);
    }
    let mut references = request.reference_images;
    if references.is_empty()
        && let Some(bytes) = request.reference_png
    {
        references.push(ReferenceImage {
            bytes,
            mime_type: request
                .reference_mime_type
                .unwrap_or_else(|| "image/png".into()),
            filename: request
                .reference_filename
                .unwrap_or_else(|| "reference.png".into()),
        });
    }
    if references.is_empty() {
        return Err("图生图缺少参考图".to_string());
    }
    for (index, reference) in references.iter().enumerate() {
        let filename = reference
            .filename
            .chars()
            .map(|character| match character {
                '"' | '\r' | '\n' => '_',
                _ => character,
            })
            .collect::<String>();
        let field_name = if index == 0 { "image" } else { "image[]" };
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; filename=\"{filename}\"\r\n"
            )
            .as_bytes(),
        );
        body.extend_from_slice(format!("Content-Type: {}\r\n\r\n", reference.mime_type).as_bytes());
        body.extend_from_slice(&reference.bytes);
        body.extend_from_slice(b"\r\n");
    }
    if let Some(mask) = request.mask_png {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        body.extend_from_slice(
            b"Content-Disposition: form-data; name=\"mask\"; filename=\"mask.png\"\r\n",
        );
        body.extend_from_slice(b"Content-Type: image/png\r\n\r\n");
        body.extend_from_slice(&mask);
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());

    let mut response = agent
        .post(&endpoint)
        .header("Authorization", format!("Bearer {}", request.api_key))
        .header(
            "Content-Type",
            format!("multipart/form-data; boundary={boundary}"),
        )
        .send(body)
        .map_err(|error| format_http_error(&endpoint, error))?;
    let payload = read_body_json(
        response
            .body_mut()
            .with_config()
            .limit(MAX_RESPONSE_BODY)
            .reader(),
        "无法解析图片编辑接口返回值",
    )?;
    parse_openai_images(agent, payload)
}

fn generate_gemini(agent: &ureq::Agent, request: ImageRequest) -> Result<Vec<ImageResult>, String> {
    let endpoint_base = request.base_url.trim_end_matches('/');
    let endpoint = format!(
        "{endpoint_base}/v1beta/models/{}:generateContent?key={}",
        request.model, request.api_key
    );
    let mut parts = vec![json!({ "text": &request.prompt })];
    if !request.reference_images.is_empty() {
        parts.extend(request.reference_images.iter().map(|reference| {
            json!({
                "inlineData": {
                    "mimeType": reference.mime_type,
                    "data": BASE64.encode(&reference.bytes)
                }
            })
        }));
    } else if let Some(bytes) = request.reference_png.as_ref() {
        parts.push(json!({
            "inlineData": {
                "mimeType": request
                    .reference_mime_type
                    .as_deref()
                    .unwrap_or("image/png"),
                "data": BASE64.encode(bytes)
            }
        }));
    }
    if request.task.is_decompose() {
        // 拆层必须单次请求获取一次完整场景的多层结果，不能像普通批量生图那样按 quantity 重复发请求。
        let body = json!({
            "contents": [{ "parts": parts }],
            "generationConfig": gemini_decompose_config(
                &request.aspect_ratio,
                &request.image_size,
                request.task == ImageTask::DecomposeForeground,
            )
        });
        let mut response = agent
            .post(&endpoint)
            .header("Content-Type", "application/json")
            .send_json(body)
            .map_err(|error| format_http_error(&endpoint, error))?;
        let payload = read_body_json(
            response
                .body_mut()
                .with_config()
                .limit(MAX_RESPONSE_BODY)
                .reader(),
            "无法解析 Gemini 拆层返回值",
        )?;
        let (images, text) = parse_gemini_images(&payload);
        if images.is_empty() {
            let detail = text.map_or_else(String::new, |t| format!("：{t}"));
            return Err(format!("Gemini 未返回拆层图片{detail}"));
        }
        return Ok(images);
    }

    let body = json!({
        "contents": [{ "parts": parts }],
        "generationConfig": gemini_generation_config(&request.aspect_ratio, &request.image_size)
    });
    let mut results = Vec::new();
    for _ in 0..request.quantity.clamp(1, 4) {
        let mut response = agent
            .post(&endpoint)
            .header("Content-Type", "application/json")
            .send_json(body.clone())
            .map_err(|error| format_http_error(&endpoint, error))?;
        let payload = read_body_json(
            response
                .body_mut()
                .with_config()
                .limit(MAX_RESPONSE_BODY)
                .reader(),
            "无法解析 Gemini 返回值",
        )?;
        let (images, _) = parse_gemini_images(&payload);
        let image = images
            .into_iter()
            .next()
            .ok_or_else(|| "Gemini 返回中没有图片数据".to_string())?;
        results.push(image);
    }
    Ok(results)
}

/// 提取 Gemini 响应中的全部非思考图片（保持 z-order 返回顺序）与首段文本说明。
fn parse_gemini_images(payload: &Value) -> (Vec<ImageResult>, Option<String>) {
    let mut images = Vec::new();
    let mut first_text = None;
    if let Some(candidates) = payload.get("candidates").and_then(Value::as_array) {
        for candidate in candidates {
            let Some(parts) = candidate
                .get("content")
                .and_then(|content| content.get("parts"))
                .and_then(Value::as_array)
            else {
                continue;
            };
            for part in parts {
                if part.get("thought").and_then(Value::as_bool) == Some(true) {
                    continue;
                }
                if first_text.is_none()
                    && let Some(text) = part.get("text").and_then(Value::as_str)
                    && !text.trim().is_empty()
                {
                    first_text = Some(text.trim().chars().take(160).collect());
                }
                if let Some(inline) = part.get("inlineData")
                    && let Some(data) = inline.get("data").and_then(Value::as_str)
                    && let Ok(bytes) = BASE64.decode(data)
                {
                    images.push(ImageResult {
                        bytes,
                        mime_type: inline
                            .get("mimeType")
                            .and_then(Value::as_str)
                            .unwrap_or("image/png")
                            .to_string(),
                    });
                }
            }
        }
    }
    (images, first_text)
}

fn parse_openai_images(agent: &ureq::Agent, payload: Value) -> Result<Vec<ImageResult>, String> {
    let entries = payload
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            payload
                .get("error")
                .and_then(|error| error.get("message"))
                .and_then(Value::as_str)
                .map(|message| format!("图片接口错误：{message}"))
                .unwrap_or_else(|| "图片接口返回中没有 data 数组".to_string())
        })?;
    entries
        .iter()
        .map(|entry| {
            if let Some(data) = entry.get("b64_json").and_then(Value::as_str) {
                return Ok(ImageResult {
                    bytes: BASE64
                        .decode(data)
                        .map_err(|error| format!("图片 Base64 数据无效：{error}"))?,
                    mime_type: "image/png".into(),
                });
            }
            if let Some(url) = entry.get("url").and_then(Value::as_str) {
                let mut response = agent
                    .get(url)
                    .call()
                    .map_err(|error| format_http_error(url, error))?;
                return Ok(ImageResult {
                    bytes: read_body_bytes(
                        response
                            .body_mut()
                            .with_config()
                            .limit(MAX_RESPONSE_BODY)
                            .reader(),
                        "无法下载生成图片",
                    )?,
                    mime_type: "image/png".into(),
                });
            }
            Err("图片接口条目没有 b64_json 或 url".to_string())
        })
        .collect()
}

fn push_field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(value.as_bytes());
    body.extend_from_slice(b"\r\n");
}

fn join_endpoint(base_url: &str, path: &str) -> String {
    let base = base_url.trim_end_matches('/');
    if base.ends_with("/v1") || base.ends_with("/v1beta") {
        format!("{base}/{path}")
    } else {
        format!("{base}/v1/{path}")
    }
}

fn normalize_size(size: &str) -> String {
    size.replace(' ', "").replace('×', "x")
}

/// 组装 Gemini 原生接口的 `generationConfig`，按比例与粒度输出 `imageConfig`。
/// 比例为 `"auto"` 时省略 `aspectRatio`，由模型根据提示词或参考图自行决定画幅。
fn gemini_generation_config(aspect_ratio: &str, image_size: &str) -> Value {
    let mut image_config = serde_json::Map::new();
    let aspect = aspect_ratio.trim();
    if !aspect.is_empty() && aspect != "auto" {
        image_config.insert("aspectRatio".into(), Value::String(aspect.to_string()));
    }
    let granularity = image_size.trim().to_ascii_uppercase();
    if !granularity.is_empty() && granularity != "AUTO" {
        image_config.insert("imageSize".into(), Value::String(granularity));
    }
    let mut config = json!({ "responseModalities": ["TEXT", "IMAGE"] });
    if !image_config.is_empty() {
        config["imageConfig"] = Value::Object(image_config);
    }
    config
}

/// 组装 Nano Banana 3 拆层请求的 `generationConfig`：
/// - `thinkingLevel: "HIGH"` 提升多层空间坐标对齐稳定性；
/// - 整图拆层 `background: "AUTO"` 保证 Layer 0 不透明；单层细拆 `background: "TRANSPARENT"` 只出透明前景子层；
/// - 比例为 `"auto"` 时省略 `aspectRatio`，由模型在图片编辑中保留输入比例；
/// - 不传 `temperature` / `topP` / `topK` / `seed`（Banana 3 对这类采样参数会直接返回 HTTP 400）。
fn gemini_decompose_config(aspect_ratio: &str, image_size: &str, foreground_only: bool) -> Value {
    let mut image_config = serde_json::Map::new();
    let aspect = aspect_ratio.trim();
    if !aspect.is_empty() && aspect != "auto" {
        image_config.insert("aspectRatio".into(), Value::String(aspect.to_string()));
    }
    let granularity = image_size.trim().to_ascii_uppercase();
    if !granularity.is_empty() && granularity != "AUTO" {
        image_config.insert("imageSize".into(), Value::String(granularity));
    }
    image_config.insert(
        "background".into(),
        Value::String(
            if foreground_only {
                "TRANSPARENT"
            } else {
                "AUTO"
            }
            .into(),
        ),
    );
    json!({
        "responseModalities": ["TEXT", "IMAGE"],
        "thinkingConfig": { "thinkingLevel": "HIGH", "includeThoughts": false },
        "imageConfig": Value::Object(image_config),
    })
}

pub fn image_mime_type(filename: &str) -> &'static str {
    match filename
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase())
        .as_deref()
    {
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        _ => "image/png",
    }
}

fn format_http_error(endpoint: &str, error: ureq::Error) -> String {
    format!("请求 {endpoint} 失败：{error}")
}

/// 读取响应体；macOS 下 ureq 在长时间分块读取时偶发 setsockopt EINVAL（InvalidInput），
/// 该错误发生在读取前，重试即可，避免大图 Base64 响应偶发解析失败。
fn read_body_bytes<R: std::io::Read>(mut reader: R, label: &str) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut invalid_streak = 0;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => return Ok(bytes),
            Ok(read) => {
                invalid_streak = 0;
                bytes.extend_from_slice(&buffer[..read]);
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::InvalidInput && invalid_streak < 8 =>
            {
                invalid_streak += 1;
            }
            Err(error) => return Err(format!("{label}：{error}")),
        }
    }
}

fn read_body_json<R: std::io::Read>(reader: R, label: &str) -> Result<Value, String> {
    let bytes = read_body_bytes(reader, label)?;
    serde_json::from_slice(&bytes).map_err(|error| format!("{label}：{error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_image_sizes() {
        assert_eq!(normalize_size("1536 × 1024"), "1536x1024");
        assert_eq!(normalize_size("1024 × 1024"), "1024x1024");
    }

    #[test]
    fn joins_openai_v1_endpoint() {
        assert_eq!(
            join_endpoint("https://example.test/v1", "images/generations"),
            "https://example.test/v1/images/generations"
        );
        assert_eq!(
            join_endpoint("https://example.test", "models"),
            "https://example.test/v1/models"
        );
    }

    #[test]
    fn filters_openai_models_to_unique_gpt_image_ids() {
        let payload = json!({
            "data": [
                { "id": "gpt-4o" },
                { "id": "gpt-image-1" },
                { "id": " text-embedding-3-large " },
                { "id": "GPT-IMAGE-1.5" },
                { "id": "openai/gpt-image-1-mini" },
                { "id": "gpt-image-1" },
                { "id": "dall-e-3" },
                { "id": "   " },
                { "name": "missing-id" }
            ]
        });
        assert_eq!(
            parse_openai_image_models(&payload).unwrap(),
            vec!["gpt-image-1", "GPT-IMAGE-1.5", "openai/gpt-image-1-mini"]
        );
        assert!(
            parse_openai_image_models(&json!({ "data": [{ "id": "gpt-5" }] }))
                .unwrap()
                .is_empty()
        );
        assert!(
            parse_openai_image_models(&json!({ "error": { "message": "bad key" } }))
                .unwrap_err()
                .contains("bad key")
        );
    }

    #[test]
    fn rejects_invalid_model_fetch_input_before_network_access() {
        assert_eq!(
            fetch_openai_image_models("", "sk-test").unwrap_err(),
            "请填写接口地址"
        );
        assert_eq!(
            fetch_openai_image_models("https://example.test/v1", "  ").unwrap_err(),
            "请填写 API Key"
        );
    }

    #[test]
    fn parses_base64_openai_result() {
        let agent: ureq::Agent = ureq::Agent::config_builder().build().into();
        let payload = json!({ "data": [{ "b64_json": BASE64.encode(b"png") }] });
        let images = parse_openai_images(&agent, payload).expect("image result");
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].bytes, b"png");
    }

    #[test]
    fn parses_large_b64_json_response_beyond_ureq_default_limit() {
        use std::io::{Read, Write};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock image server");
        let address = listener.local_addr().unwrap();
        let expected = vec![7u8; 8 * 1024 * 1024];
        let body = json!({ "data": [{ "b64_json": BASE64.encode(&expected) }] }).to_string();
        assert!(
            body.len() > 10 * 1024 * 1024,
            "测试响应需超过 ureq 默认 10 MiB 上限"
        );

        let server = std::thread::spawn(move || -> std::io::Result<()> {
            let (mut stream, _) = listener.accept().expect("accept generation request");
            stream.set_read_timeout(Some(Duration::from_secs(5)))?;
            let mut bytes = Vec::new();
            let mut buffer = [0u8; 16 * 1024];
            let header_end = loop {
                if let Some(pos) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                    break pos + 4;
                }
                let read = stream.read(&mut buffer)?;
                if read == 0 {
                    return Ok(());
                }
                bytes.extend_from_slice(&buffer[..read]);
            };
            let headers = String::from_utf8_lossy(&bytes[..header_end]).to_ascii_lowercase();
            let content_length = headers
                .lines()
                .find_map(|line| {
                    line.strip_prefix("content-length:")
                        .and_then(|value| value.trim().parse::<usize>().ok())
                })
                .unwrap_or(0);
            while bytes.len() < header_end + content_length {
                let read = stream.read(&mut buffer)?;
                if read == 0 {
                    break;
                }
                bytes.extend_from_slice(&buffer[..read]);
            }
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes())?;
            stream.flush()?;
            stream.shutdown(std::net::Shutdown::Write)?;
            while let Ok(read) = stream.read(&mut buffer) {
                if read == 0 {
                    break;
                }
            }
            Ok(())
        });

        let request = ImageRequest {
            base_url: format!("http://{address}/v1"),
            api_key: "sk-test".into(),
            protocol: "openai_compatible".into(),
            model: "gpt-image-1.5".into(),
            prompt: "大图".into(),
            quantity: 1,
            task: ImageTask::Generate,
            size: "4096x2304".into(),
            aspect_ratio: "16:9".into(),
            image_size: "4K".into(),
            quality: Some("high".into()),
            output_format: Some("png".into()),
            reference_png: None,
            reference_mime_type: None,
            reference_filename: None,
            reference_images: Vec::new(),
            mask_png: None,
        };
        let images = generate(request);
        server.join().unwrap().expect("mock server");
        let images = images.expect("large base64 response");
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].bytes, expected);
    }

    #[test]
    fn maps_reference_image_mime_types() {
        assert_eq!(image_mime_type("reference.JPG"), "image/jpeg");
        assert_eq!(image_mime_type("reference.webp"), "image/webp");
        assert_eq!(image_mime_type("reference.png"), "image/png");
        assert_eq!(image_mime_type("reference"), "image/png");
    }

    #[test]
    fn rejects_masks_for_gemini_before_network_access() {
        let request = ImageRequest {
            base_url: "https://example.test".into(),
            api_key: "test-key".into(),
            protocol: "Gemini 原生".into(),
            model: "gemini-2.5-flash-image".into(),
            prompt: "局部修改".into(),
            quantity: 1,
            task: ImageTask::Generate,
            size: "1024x1024".into(),
            aspect_ratio: "1:1".into(),
            image_size: "1K".into(),
            quality: None,
            output_format: None,
            reference_png: Some(vec![1, 2, 3]),
            reference_mime_type: Some("image/png".into()),
            reference_filename: Some("reference.png".into()),
            reference_images: Vec::new(),
            mask_png: Some(vec![4, 5, 6]),
        };
        assert_eq!(
            generate(request).unwrap_err(),
            "当前 Gemini 接口不支持局部蒙版重绘"
        );
    }

    #[test]
    fn builds_gemini_image_config_from_ratio_and_granularity() {
        let config = gemini_generation_config("16:9", "2k");
        assert_eq!(config["responseModalities"], json!(["TEXT", "IMAGE"]));
        assert_eq!(config["imageConfig"]["aspectRatio"], "16:9");
        assert_eq!(config["imageConfig"]["imageSize"], "2K");

        let auto_ratio = gemini_generation_config("auto", "4K");
        assert!(auto_ratio["imageConfig"].get("aspectRatio").is_none());
        assert_eq!(auto_ratio["imageConfig"]["imageSize"], "4K");

        let all_auto = gemini_generation_config("auto", "");
        assert!(all_auto.get("imageConfig").is_none());
    }

    type MockRequestLog = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

    fn spawn_mock_image_server(
        response_json: String,
        expected_requests: usize,
    ) -> (String, MockRequestLog, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::sync::{Arc, Mutex};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind mock server");
        let address = listener.local_addr().unwrap();
        let captured: MockRequestLog = Arc::new(Mutex::new(Vec::new()));
        let captured_in_thread = Arc::clone(&captured);
        let handle = std::thread::spawn(move || {
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().expect("accept request");
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut bytes = Vec::new();
                let mut buffer = [0u8; 16 * 1024];
                let header_end = loop {
                    if let Some(pos) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
                        break pos + 4;
                    }
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        return;
                    }
                    bytes.extend_from_slice(&buffer[..read]);
                };
                let headers = String::from_utf8_lossy(&bytes[..header_end]).into_owned();
                let content_length = headers
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .and_then(|value| value.trim().parse::<usize>().ok())
                    })
                    .unwrap_or(0);
                while bytes.len() < header_end + content_length {
                    let read = stream.read(&mut buffer).unwrap();
                    if read == 0 {
                        break;
                    }
                    bytes.extend_from_slice(&buffer[..read]);
                }
                let body = bytes[header_end..header_end + content_length].to_vec();
                captured_in_thread.lock().unwrap().push((headers, body));
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response_json}",
                    response_json.len()
                );
                stream.write_all(response.as_bytes()).unwrap();
                stream.flush().unwrap();
            }
        });
        (format!("http://{address}"), captured, handle)
    }

    fn sample_request(base_url: String, protocol: &str, task: ImageTask) -> ImageRequest {
        ImageRequest {
            base_url,
            api_key: "test-key".into(),
            protocol: protocol.into(),
            model: "gemini-nano-banana-3".into(),
            prompt: "拆分为独立图层".into(),
            quantity: 4,
            task,
            size: "2048x1536".into(),
            aspect_ratio: "auto".into(),
            image_size: "2k".into(),
            quality: None,
            output_format: None,
            reference_png: Some(b"source-image".to_vec()),
            reference_mime_type: Some("image/png".into()),
            reference_filename: Some("source.png".into()),
            reference_images: Vec::new(),
            mask_png: None,
        }
    }

    #[test]
    fn decompose_gemini_collects_all_non_thought_layers_in_single_request() {
        let payload = json!({
            "candidates": [{
                "content": {
                    "parts": [
                        { "text": "拆解说明" },
                        { "thought": true, "inlineData": { "mimeType": "image/png", "data": BASE64.encode(b"thought") } },
                        { "inlineData": { "mimeType": "image/png", "data": BASE64.encode(b"layer-0") } },
                        { "inlineData": { "mimeType": "image/jpeg", "data": BASE64.encode(b"layer-1") } },
                        { "inlineData": { "mimeType": "image/png", "data": BASE64.encode(b"layer-2") } }
                    ]
                }
            }]
        })
        .to_string();
        let (base_url, captured, handle) = spawn_mock_image_server(payload, 1);
        let images = generate(sample_request(
            base_url,
            "gemini_native",
            ImageTask::DecomposeScene,
        ))
        .expect("decompose layers");
        handle.join().unwrap();

        assert_eq!(images.len(), 3);
        assert_eq!(images[0].bytes, b"layer-0");
        assert_eq!(images[1].bytes, b"layer-1");
        assert_eq!(images[1].mime_type, "image/jpeg");
        assert_eq!(images[2].bytes, b"layer-2");

        let requests = captured.lock().unwrap();
        assert_eq!(requests.len(), 1, "quantity=4 时拆层也只能发送一次请求");
        assert!(
            requests[0].0.starts_with(
                "POST /v1beta/models/gemini-nano-banana-3:generateContent?key=test-key "
            )
        );
        let body: Value = serde_json::from_slice(&requests[0].1).unwrap();
        let config = &body["generationConfig"];
        assert_eq!(config["thinkingConfig"]["thinkingLevel"], "HIGH");
        assert_eq!(config["imageConfig"]["background"], "AUTO");
        assert_eq!(config["imageConfig"]["imageSize"], "2K");
        assert!(config["imageConfig"].get("aspectRatio").is_none());
        assert!(config.get("temperature").is_none());
        assert!(config.get("topP").is_none());
        assert!(config.get("seed").is_none());
    }

    #[test]
    fn decompose_foreground_sets_transparent_background_and_reports_text_errors() {
        let (base_url, captured, handle) = spawn_mock_image_server(
            json!({
                "candidates": [{ "content": { "parts": [
                    { "inlineData": { "mimeType": "image/png", "data": BASE64.encode(b"sub-a") } },
                    { "inlineData": { "mimeType": "image/png", "data": BASE64.encode(b"sub-b") } }
                ] } }]
            })
            .to_string(),
            1,
        );
        let images = generate(sample_request(
            base_url,
            "gemini_native",
            ImageTask::DecomposeForeground,
        ))
        .expect("foreground sublayers");
        handle.join().unwrap();
        assert_eq!(images.len(), 2);
        let requests = captured.lock().unwrap();
        let body: Value = serde_json::from_slice(&requests[0].1).unwrap();
        assert_eq!(
            body["generationConfig"]["imageConfig"]["background"],
            "TRANSPARENT"
        );

        let (base_url, _, handle) = spawn_mock_image_server(
            json!({
                "candidates": [{ "content": { "parts": [{ "text": "图片过于复杂，无法拆解" }] } }]
            })
            .to_string(),
            1,
        );
        let error = generate(sample_request(
            base_url,
            "gemini_native",
            ImageTask::DecomposeScene,
        ))
        .unwrap_err();
        handle.join().unwrap();
        assert!(
            error.contains("图片过于复杂，无法拆解"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn decompose_openai_edit_forces_n1_and_returns_all_entries() {
        let payload = json!({
            "data": [
                { "b64_json": BASE64.encode(b"openai-layer-0") },
                { "b64_json": BASE64.encode(b"openai-layer-1") }
            ]
        })
        .to_string();
        let (base_url, captured, handle) = spawn_mock_image_server(payload, 1);
        let images = generate(sample_request(
            base_url,
            "openai_compatible",
            ImageTask::DecomposeScene,
        ))
        .expect("openai layers");
        handle.join().unwrap();
        assert_eq!(images.len(), 2);
        assert_eq!(images[0].bytes, b"openai-layer-0");
        assert_eq!(images[1].bytes, b"openai-layer-1");

        let requests = captured.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert!(requests[0].0.starts_with("POST /v1/images/edits "));
        let body_text = String::from_utf8_lossy(&requests[0].1);
        assert!(body_text.contains("name=\"n\"\r\n\r\n1\r\n"));
    }
}
