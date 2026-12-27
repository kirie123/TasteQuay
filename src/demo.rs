//! A self-contained, fictional brief. It never writes a preference or a decision.
use crate::{conflict, Access, Result, Store};
use base64::{engine::general_purpose::STANDARD, Engine};
use serde_json::{json, Value};

pub fn seed(store: &Store, access: &Access) -> Result<Value> {
    let stats = store.stats()?;
    if stats["sessions"] != 0
        || stats["assets"] != 0
        || stats["proposed"] != 0
        || stats["confirmed"] != 0
    {
        return Err(conflict(
            "Demo requires an empty library. Try --home ./demo-data demo.",
        ));
    }
    let s=store.call("session_manage",json!({"action":"create","project":"open-studio",
        "title":"询价整理工作坊","goal":"让销售负责人一眼看懂活动内容，愿意带一份脱敏样例参加演示。",
        "artifact_type":"poster","channel":"社交媒体","audience":"销售负责人",
        "constraints":"不虚构节省时间或成交数据，保留现场演示邀请。"}),access)?;
    let posters: [(&str, &[u8]); 3] = [
        ("收件箱", include_bytes!("../examples/poster-0.png")),
        ("对话整理", include_bytes!("../examples/poster-1.png")),
        ("单据核对", include_bytes!("../examples/poster-2.png")),
    ];
    for (title, data) in posters {
        store.call(
            "candidate_submit",
            json!({"session_id":s["session_id"],"round":1,
            "title":title,"artifact":{"base64":STANDARD.encode(data)}}),
            access,
        )?;
    }
    store.call(
        "review_request",
        json!({"session_id":s["session_id"],"round":1,
        "blind":true,"question":"哪一张让你愿意带着自己的询价单来试试？"}),
        access,
    )
}
