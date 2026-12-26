use crate::discourse::error_codec::is_discourse_unauthenticated;
use crate::discourse::topic_read::{build_badge_lookup_maps, parse_post_json};
use crate::discourse::types::{
    DiscourseError, DiscourseStepOutput, HttpRequestSpec, HttpResponseInput, LINUX_DO_ORIGIN,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

pub fn step_post_write(
    op: &str,
    params: &Value,
    step_state: Option<&Value>,
    http: Option<&HttpResponseInput>,
) -> DiscourseStepOutput {
    match op {
        "fetch_post_raw" => step_fetch_post_raw(params, step_state, http),
        "create_topic" => step_create_topic(params, http),
        "create_reply" => step_create_reply(params, http),
        "update_post" => step_update_post(params, http),
        "update_topic_metadata" => step_update_topic_metadata(params, http),
        "delete_post" => step_delete_post(params, http),
        _ => DiscourseStepOutput::Error {
            error: DiscourseError::invalid_params(format!("unknown post_write op: {op}")),
        },
    }
}

fn is_enqueued_submission(obj: &Value) -> bool {
    obj.get("action")
        .and_then(Value::as_str)
        .is_some_and(|a| a.eq_ignore_ascii_case("enqueued"))
        || obj
            .get("pending_post")
            .and_then(|p| p.get("id"))
            .and_then(Value::as_i64)
            .is_some_and(|id| id > 0)
}

/// Canonical Discourse tag payload serializer (mirrors Discourse `serialize-tags.js`).
///
/// Always produces a JSON array of `{ "id": <positive_int>, "name": <str> }` (when ID is known)
/// or `{ "name": <str> }` objects so Rails `PostsController#create` and `TopicsController#update`
/// always receive a real `Array` (never `tags[0]` Hash / scalar string that triggers 400
/// `Discourse::InvalidParameters.new(:tags)`).
///
/// Accepts `params.tags` as strings or `{id?, name}` objects, plus optional `params.tagIds` map.
/// Returns `None` when `params.tags` is absent/null (caller should omit `"tags"`).
fn serialize_discourse_tags(params: &Value) -> Option<Vec<Value>> {
    let tags_arr = params.get("tags")?.as_array()?;
    let mut id_lookup: std::collections::HashMap<String, i64> = std::collections::HashMap::new();
    if let Some(id_map) = params.get("tagIds").and_then(Value::as_object) {
        for (k, v) in id_map {
            let clean_key = k.trim().trim_start_matches('#').trim().to_lowercase();
            if let Some(id) = v.as_i64().filter(|&id| id > 0) {
                if !clean_key.is_empty() {
                    id_lookup.insert(clean_key, id);
                }
            }
        }
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut out: Vec<Value> = Vec::with_capacity(tags_arr.len());
    for item in tags_arr {
        let (raw_name, explicit_id) = if let Some(s) = item.as_str() {
            (s, None)
        } else if let Some(obj) = item.as_object() {
            let name = obj
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let id = obj.get("id").and_then(Value::as_i64).filter(|&v| v > 0);
            (name, id)
        } else {
            continue;
        };
        let clean = raw_name.trim().trim_start_matches('#').trim();
        if clean.is_empty() {
            continue;
        }
        let lower = clean.to_lowercase();
        if !seen.insert(lower.clone()) {
            continue;
        }
        let resolved_id = explicit_id.or_else(|| id_lookup.get(&lower).copied());
        if let Some(id) = resolved_id {
            out.push(json!({ "id": id, "name": clean }));
        } else {
            out.push(json!({ "name": clean }));
        }
    }
    Some(out)
}

fn step_create_topic(params: &Value, http: Option<&HttpResponseInput>) -> DiscourseStepOutput {
    let Some(resp) = http else {
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        let raw = params.get("raw").and_then(Value::as_str).unwrap_or_default();
        let category_id = params.get("categoryId").and_then(Value::as_i64).unwrap_or(0);
        if title.is_empty() || raw.trim().is_empty() || category_id <= 0 {
            return DiscourseStepOutput::Error {
                error: DiscourseError::invalid_params("标题、正文与分类不能为空"),
            };
        }
        let mut payload = serde_json::Map::new();
        payload.insert("title".to_string(), json!(title));
        payload.insert("raw".to_string(), json!(raw));
        payload.insert("category".to_string(), json!(category_id));
        payload.insert("nested_post".to_string(), json!(true));
        if let Some(arch) = params
            .get("archetype")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            payload.insert("archetype".to_string(), json!(arch));
        }
        if let Some(is_warn) = params.get("isWarning").and_then(Value::as_bool) {
            payload.insert("is_warning".to_string(), json!(is_warn));
        }
        if let Some(dk) = params
            .get("draftKey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            payload.insert("draft_key".to_string(), json!(dk));
        }
        if let Some(ms) = params.get("typingDurationMs").and_then(Value::as_i64).filter(|&v| v > 0) {
            payload.insert("typing_duration_msecs".to_string(), json!(ms));
        }
        if let Some(ms) = params
            .get("composerOpenDurationMs")
            .and_then(Value::as_i64)
            .filter(|&v| v > 0)
        {
            payload.insert("composer_open_duration_msecs".to_string(), json!(ms));
        }
        if let Some(tags) = serialize_discourse_tags(params) {
            if !tags.is_empty() {
                payload.insert("tags".to_string(), Value::Array(tags));
            }
        }
        let referer = params
            .get("referer")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with(LINUX_DO_ORIGIN))
            .unwrap_or("https://linux.do/latest");
        return DiscourseStepOutput::Http {
            request: HttpRequestSpec::post_json(
                format!("{LINUX_DO_ORIGIN}/posts.json"),
                Value::Object(payload).to_string(),
                "create_topic",
            )
            .with_referer(referer),
            next_state: json!({ "stage": "done" }),
        };
    };

    if let Some(err) = DiscourseError::check_write_submission_response(resp, "发布话题失败，请检查内容后重试") {
        return DiscourseStepOutput::Error { error: err };
    }
    let Ok(root) = serde_json::from_str::<Value>(resp.body.trim()) else {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "未收到发帖回执，请先查看话题列表再决定是否重发",
        );
        err.code = "unconfirmed".to_string();
        return DiscourseStepOutput::Error { error: err };
    };
    if is_enqueued_submission(&root) {
        return DiscourseStepOutput::Done {
            data: json!({ "enqueued": true, "topicId": 0 }),
        };
    }
    let topic_id = root
        .get("topic_id")
        .and_then(Value::as_i64)
        .or_else(|| root.get("post").and_then(|p| p.get("topic_id")).and_then(Value::as_i64))
        .filter(|&v| v > 0);
    if let Some(tid) = topic_id {
        DiscourseStepOutput::Done {
            data: json!({ "enqueued": false, "topicId": tid }),
        }
    } else {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "未收到发帖回执，请先查看话题列表再决定是否重发",
        );
        err.code = "unconfirmed".to_string();
        DiscourseStepOutput::Error { error: err }
    }
}

fn step_create_reply(params: &Value, http: Option<&HttpResponseInput>) -> DiscourseStepOutput {
    let topic_id = params.get("topicId").and_then(Value::as_i64).unwrap_or(0);
    let reply_to = params
        .get("replyToPostNumber")
        .and_then(Value::as_i64)
        .filter(|&v| v > 0);
    let Some(resp) = http else {
        let raw = params.get("raw").and_then(Value::as_str).unwrap_or_default();
        if topic_id <= 0 || raw.trim().is_empty() {
            return DiscourseStepOutput::Error {
                error: DiscourseError::invalid_params("回复内容不能为空"),
            };
        }
        let mut form = BTreeMap::new();
        form.insert("topic_id".to_string(), topic_id.to_string());
        form.insert("raw".to_string(), raw.to_string());
        form.insert("nested_post".to_string(), "true".to_string());
        if let Some(rn) = reply_to {
            form.insert("reply_to_post_number".to_string(), rn.to_string());
        }
        if let Some(arch) = params
            .get("archetype")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            form.insert("archetype".to_string(), arch.to_string());
        }
        if let Some(is_warn) = params.get("isWarning").and_then(Value::as_bool) {
            form.insert("is_warning".to_string(), if is_warn { "true" } else { "false" }.to_string());
        }
        if let Some(dk) = params
            .get("draftKey")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            form.insert("draft_key".to_string(), dk.to_string());
        }
        if let Some(ms) = params.get("typingDurationMs").and_then(Value::as_i64).filter(|&v| v > 0) {
            form.insert("typing_duration_msecs".to_string(), ms.to_string());
        }
        if let Some(ms) = params
            .get("composerOpenDurationMs")
            .and_then(Value::as_i64)
            .filter(|&v| v > 0)
        {
            form.insert("composer_open_duration_msecs".to_string(), ms.to_string());
        }
        let default_ref = format!("{LINUX_DO_ORIGIN}/t/{topic_id}");
        let referer = params
            .get("referer")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with(LINUX_DO_ORIGIN))
            .unwrap_or(&default_ref);
        return DiscourseStepOutput::Http {
            request: HttpRequestSpec::post_form(
                format!("{LINUX_DO_ORIGIN}/posts.json"),
                form,
                "create_reply",
            )
            .with_referer(referer),
            next_state: json!({ "stage": "done" }),
        };
    };

    if let Some(err) = DiscourseError::check_write_submission_response(resp, "发布回复失败，请稍后重试") {
        return DiscourseStepOutput::Error { error: err };
    }
    let Ok(root) = serde_json::from_str::<Value>(resp.body.trim()) else {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "未收到回复回执，请先查看话题再决定是否重发",
        );
        err.code = "unconfirmed".to_string();
        return DiscourseStepOutput::Error { error: err };
    };
    if is_enqueued_submission(&root) {
        return DiscourseStepOutput::Done {
            data: json!({ "enqueued": true, "post": Value::Null }),
        };
    }
    let post_obj = root.get("post").filter(|v| v.is_object()).unwrap_or(&root);
    let pid = post_obj.get("id").and_then(Value::as_i64).unwrap_or(0);
    let pnum = post_obj.get("post_number").and_then(Value::as_i64).unwrap_or(0);
    let resp_tid = post_obj.get("topic_id").and_then(Value::as_i64).unwrap_or(topic_id);
    let strict_post_num = params
        .get("requirePostNumber")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if pid <= 0 || (strict_post_num && pnum <= 0) || (resp_tid > 0 && resp_tid != topic_id) {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "未收到回复回执，请先查看话题再决定是否重发",
        );
        err.code = "unconfirmed".to_string();
        return DiscourseStepOutput::Error { error: err };
    }
    let (b, ub, uu) = build_badge_lookup_maps(&root);
    let mut parsed = parse_post_json(post_obj, &b, &ub, &uu, None, None);
    if parsed.get("topicId").and_then(Value::as_i64).unwrap_or(0) <= 0 {
        parsed["topicId"] = json!(topic_id);
    }
    if let Some(rn) = reply_to {
        if parsed.get("replyToPostNumber").and_then(Value::as_i64).is_none() {
            parsed["replyToPostNumber"] = json!(rn);
        }
    }
    DiscourseStepOutput::Done {
        data: json!({ "enqueued": false, "post": parsed }),
    }
}

fn step_update_post(params: &Value, http: Option<&HttpResponseInput>) -> DiscourseStepOutput {
    let post_id = params.get("postId").and_then(Value::as_i64).unwrap_or(0);
    let topic_id = params.get("topicId").and_then(Value::as_i64).unwrap_or(0);
    let Some(resp) = http else {
        let raw = params.get("raw").and_then(Value::as_str).unwrap_or_default();
        if post_id <= 0 || raw.trim().is_empty() {
            return DiscourseStepOutput::Error {
                error: DiscourseError::invalid_params("编辑内容不能为空"),
            };
        }
        let mut form = BTreeMap::new();
        form.insert("post[raw]".to_string(), raw.to_string());
        let include_empty_reason = params
            .get("includeEmptyEditReason")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let edit_reason = params
            .get("editReason")
            .and_then(Value::as_str)
            .map(str::trim)
            .unwrap_or_default();
        if !edit_reason.is_empty() || include_empty_reason {
            form.insert("post[edit_reason]".to_string(), edit_reason.to_string());
        }
        let mut req = HttpRequestSpec::put_form(
            format!("{LINUX_DO_ORIGIN}/posts/{post_id}.json"),
            form,
            "update_post",
        );
        if let Some(r) = params
            .get("referer")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| s.starts_with(LINUX_DO_ORIGIN))
        {
            req = req.with_referer(r);
        } else if topic_id > 0 {
            req = req.with_referer(format!("{LINUX_DO_ORIGIN}/t/topic/{topic_id}"));
        }
        return DiscourseStepOutput::Http {
            request: req,
            next_state: json!({ "stage": "done" }),
        };
    };

    if let Some(err) = DiscourseError::check_write_submission_response(resp, "更新帖子失败，请稍后重试") {
        return DiscourseStepOutput::Error { error: err };
    }
    let Ok(root) = serde_json::from_str::<Value>(resp.body.trim()) else {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "编辑结果未确认，请核对原帖",
        );
        err.code = "unconfirmed".to_string();
        return DiscourseStepOutput::Error { error: err };
    };
    let post_obj = root.get("post").filter(|v| v.is_object()).unwrap_or(&root);
    let pid = post_obj.get("id").and_then(Value::as_i64).unwrap_or(0);
    if pid != post_id {
        let mut err = DiscourseError::from_http_write(
            resp.status,
            &resp.body,
            false,
            false,
            "编辑结果未确认，请核对原帖",
        );
        err.code = "unconfirmed".to_string();
        return DiscourseStepOutput::Error { error: err };
    }
    let (b, ub, uu) = build_badge_lookup_maps(&root);
    let mut parsed = parse_post_json(post_obj, &b, &ub, &uu, None, None);
    if topic_id > 0 && parsed.get("topicId").and_then(Value::as_i64).unwrap_or(0) <= 0 {
        parsed["topicId"] = json!(topic_id);
    }
    DiscourseStepOutput::Done {
        data: json!({ "post": parsed }),
    }
}

fn step_fetch_post_raw(
    params: &Value,
    step_state: Option<&Value>,
    http: Option<&HttpResponseInput>,
) -> DiscourseStepOutput {
    let post_id = params.get("postId").and_then(Value::as_i64).unwrap_or(0);
    let topic_id = params.get("topicId").and_then(Value::as_i64).unwrap_or(0);
    let post_number = params.get("postNumber").and_then(Value::as_i64).unwrap_or(0);
    if post_id <= 0 && (topic_id <= 0 || post_number <= 0) {
        return DiscourseStepOutput::Done {
            data: json!({ "raw": Value::Null }),
        };
    }
    let stage = step_state
        .and_then(|s| s.get("stage").and_then(Value::as_str))
        .unwrap_or("post_json");

    match (stage, http) {
        (_, None) if post_id > 0 => DiscourseStepOutput::Http {
            request: HttpRequestSpec::get(
                format!("{LINUX_DO_ORIGIN}/posts/{post_id}.json"),
                "fetch_post_raw_json",
            ),
            next_state: json!({ "stage": "post_json" }),
        },
        (_, None) => DiscourseStepOutput::Http {
            request: HttpRequestSpec::get(
                format!("{LINUX_DO_ORIGIN}/raw/{topic_id}/{post_number}"),
                "fetch_post_raw_text",
            )
            .with_header("Accept", "text/plain"),
            next_state: json!({ "stage": "raw_text" }),
        },
        ("post_json", Some(resp)) => {
            let unauth = resp.is_unauthenticated
                || is_discourse_unauthenticated(resp.status, &resp.body, resp.is_challenge);
            if resp.is_challenge || unauth || resp.status == 401 || resp.status == 429 {
                return DiscourseStepOutput::Error {
                    error: DiscourseError::from_http(
                        resp.status,
                        &resp.body,
                        resp.is_challenge,
                        unauth,
                        "读取帖子原始内容失败",
                    ),
                };
            }
            if (200..300).contains(&resp.status) {
                if let Ok(root) = serde_json::from_str::<Value>(resp.body.trim()) {
                    let post = root.get("post").filter(|v| v.is_object()).unwrap_or(&root);
                    if let Some(raw) = post
                        .get("raw")
                        .and_then(Value::as_str)
                        .filter(|s| !s.trim().is_empty())
                    {
                        let resolved_pn = post
                            .get("post_number")
                            .and_then(Value::as_i64)
                            .filter(|&v| v > 0)
                            .unwrap_or(post_number);
                        let resolved_tid = post
                            .get("topic_id")
                            .and_then(Value::as_i64)
                            .filter(|&v| v > 0)
                            .unwrap_or(topic_id);
                        return DiscourseStepOutput::Done {
                            data: json!({
                                "raw": raw,
                                "postNumber": resolved_pn,
                                "topicId": resolved_tid,
                            }),
                        };
                    }
                }
            }
            if topic_id > 0 && post_number > 0 {
                return DiscourseStepOutput::Http {
                    request: HttpRequestSpec::get(
                        format!("{LINUX_DO_ORIGIN}/raw/{topic_id}/{post_number}"),
                        "fetch_post_raw_text",
                    )
                    .with_header("Accept", "text/plain"),
                    next_state: json!({ "stage": "raw_text" }),
                };
            }
            if !(200..300).contains(&resp.status) {
                return DiscourseStepOutput::Error {
                    error: DiscourseError::from_http(
                        resp.status,
                        &resp.body,
                        false,
                        false,
                        "读取帖子原始内容失败",
                    ),
                };
            }
            DiscourseStepOutput::Done {
                data: json!({ "raw": Value::Null }),
            }
        }
        (_, Some(resp)) => {
            let unauth = resp.is_unauthenticated
                || is_discourse_unauthenticated(resp.status, &resp.body, resp.is_challenge);
            if resp.is_challenge || unauth || resp.status == 401 || resp.status == 429 {
                return DiscourseStepOutput::Error {
                    error: DiscourseError::from_http(
                        resp.status,
                        &resp.body,
                        resp.is_challenge,
                        unauth,
                        "读取帖子原始内容失败",
                    ),
                };
            }
            if (200..300).contains(&resp.status) {
                let trimmed_start = resp.body.trim_start();
                let low = trimmed_start.get(..15).unwrap_or(trimmed_start).to_ascii_lowercase();
                if !low.starts_with("<!doctype") && !low.starts_with("<html") {
                    let text = resp.body.trim();
                    if !text.is_empty() {
                        return DiscourseStepOutput::Done {
                            data: json!({
                                "raw": text,
                                "postNumber": post_number,
                                "topicId": topic_id,
                            }),
                        };
                    }
                }
            }
            DiscourseStepOutput::Done {
                data: json!({ "raw": Value::Null }),
            }
        }
    }
}

fn step_update_topic_metadata(
    params: &Value,
    http: Option<&HttpResponseInput>,
) -> DiscourseStepOutput {
    let topic_id = params.get("topicId").and_then(Value::as_i64).unwrap_or(0);
    let Some(resp) = http else {
        if topic_id <= 0 {
            return DiscourseStepOutput::Error {
                error: DiscourseError::invalid_params("话题编号无效"),
            };
        }
        let title = params
            .get("title")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let include_cat_tags = params
            .get("includeCategoryAndTags")
            .and_then(Value::as_bool)
            .unwrap_or(true);
        let mut payload = serde_json::Map::new();
        if let Some(t) = title {
            payload.insert("title".to_string(), json!(t));
        }
        if include_cat_tags {
            if let Some(cid) = params.get("categoryId").and_then(Value::as_i64).filter(|&v| v > 0) {
                payload.insert("category_id".to_string(), json!(cid));
            }
            if let Some(tags) = serialize_discourse_tags(params) {
                payload.insert("tags".to_string(), Value::Array(tags));
            }
        }
        if payload.is_empty() {
            return DiscourseStepOutput::Error {
                error: DiscourseError::invalid_params("请至少提供标题、分类或标签中的一项修改"),
            };
        }
        return DiscourseStepOutput::Http {
            request: HttpRequestSpec::put_json(
                format!("{LINUX_DO_ORIGIN}/t/-/{topic_id}.json"),
                Value::Object(payload).to_string(),
                "update_topic_metadata",
            )
            .with_referer(format!("{LINUX_DO_ORIGIN}/t/{topic_id}")),
            next_state: json!({ "stage": "done" }),
        };
    };
    let unauth = resp.is_unauthenticated
        || is_discourse_unauthenticated(resp.status, &resp.body, resp.is_challenge);
    if resp.is_challenge || !(200..300).contains(&resp.status) {
        return DiscourseStepOutput::Error {
            error: DiscourseError::from_http_write(
                resp.status,
                &resp.body,
                resp.is_challenge,
                unauth,
                "更新话题信息失败",
            ),
        };
    }
    if let Some(err) = DiscourseError::check_2xx_business_error(resp.status, &resp.body, unauth, "更新话题信息失败") {
        return DiscourseStepOutput::Error { error: err };
    }
    let updated_title = serde_json::from_str::<Value>(resp.body.trim())
        .ok()
        .and_then(|v| {
            v.get("basic_topic")
                .and_then(|bt| bt.get("title"))
                .and_then(Value::as_str)
                .or_else(|| v.get("title").and_then(Value::as_str))
                .map(ToOwned::to_owned)
        });
    DiscourseStepOutput::Done {
        data: json!({ "ok": true, "title": updated_title }),
    }
}

fn step_delete_post(params: &Value, http: Option<&HttpResponseInput>) -> DiscourseStepOutput {
    let post_id = params.get("postId").and_then(Value::as_i64).unwrap_or(0);
    if post_id <= 0 {
        return DiscourseStepOutput::Error {
            error: DiscourseError::invalid_params("无效的帖子编号"),
        };
    }
    let Some(resp) = http else {
        return DiscourseStepOutput::Http {
            request: HttpRequestSpec::delete(
                format!("{LINUX_DO_ORIGIN}/posts/{post_id}.json"),
                "delete_post",
            ),
            next_state: json!({ "stage": "done" }),
        };
    };
    let unauth = resp.is_unauthenticated
        || is_discourse_unauthenticated(resp.status, &resp.body, resp.is_challenge);
    if resp.is_challenge || !(200..300).contains(&resp.status) {
        return DiscourseStepOutput::Error {
            error: DiscourseError::from_http_write(
                resp.status,
                &resp.body,
                resp.is_challenge,
                unauth,
                "删除帖子失败",
            ),
        };
    }
    if let Some(err) = DiscourseError::check_2xx_business_error(resp.status, &resp.body, unauth, "删除帖子失败") {
        return DiscourseStepOutput::Error { error: err };
    }
    DiscourseStepOutput::Done {
        data: json!({ "ok": true }),
    }
}
