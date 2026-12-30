//! Text for the native widget and tray, which have no access to the web UI's translations.

pub fn say(ar: bool, key: &str) -> &'static str {
    let (a, e) = match key {
        "mode-raw" => ("نص خام", "Raw text"),
        "mode-clean" => ("نص مرتّب", "Clean text"),
        "mode-smart" => ("تنسيق ذكي", "Smart formatting"),
        "no-model" => ("ما في نموذج بعد. افتح صوت ونزّل واحد", "No model yet. Open SAWT to download one"),
        "mic-missing" => ("ما لقيت ميكروفون", "No microphone found"),
        "mic-denied" => ("ويندوز مانع الوصول للميكروفون", "Windows is blocking microphone access"),
        "mic-busy" => ("الميكروفون مشغول ببرنامج تاني", "Another app is using the microphone"),
        "mic-failed" => ("ما قدرت شغّل الميكروفون", "Could not start the microphone"),
        "mic-lost" => ("انفصل الميكروفون. كتبت اللي سمعته", "Microphone disconnected. Kept what was heard"),
        "demo" => ("هيك رح يبيّن كلامك وإنت عم تحكي", "This is how your words will appear"),
        "nothing" => ("ما سمعت كلام", "No speech heard"),
        "changed" => ("تغيّرت النافذة. النص منسوخ، الصقه بـ Ctrl+V", "Window changed. Text copied, press Ctrl+V"),
        "elevated" => ("البرنامج بصلاحيات مدير. النص منسوخ، الصقه بـ Ctrl+V", "App runs as administrator. Text copied, press Ctrl+V"),
        "blocked" => ("التطبيق رفض الكتابة. النص منسوخ، الصقه بـ Ctrl+V", "App refused input. Text copied, press Ctrl+V"),
        "engine" => ("تعطّل المحرّك. التفاصيل بنافذة صوت", "The engine failed. See the SAWT window"),
        "tray-open" => ("افتح صوت", "Open SAWT"),
        "tray-talk" => ("ابدأ / أوقف التسجيل", "Start / stop recording"),
        "tray-quit" => ("إغلاق", "Quit"),
        _ => ("", ""),
    };
    if ar { a } else { e }
}
