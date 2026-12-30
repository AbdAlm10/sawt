import { createContext, useContext } from "react";

const ar = {
  home: "الرئيسية", history: "السجل", models: "النماذج", dictionary: "القاموس", settings: "الإعدادات", close: "إغلاق", minimize: "تصغير", maximize: "تكبير",

  say: "احكي، وصوت بيكتب.",
  press: "اضغط", fromAnywhere: "من أي تطبيق",
  hintEnter: "الاختصار بيبدأ التسجيل بس.",
  hintSmart: "ضغطة سريعة تبدأ وضغطة توقف، أو ضلّك ضاغط وإنت عم تحكي.",
  hintToggle: "ضغطة تبدأ وضغطة توقف.",
  hintHold: "ضلّك ضاغط وإنت عم تحكي، واترك لما تخلص.",
  hintSubmit: "«{k}» بيكتب النص.", hintCancel: "«{k}» بيلغي.",
  tryHere: "جرّب هون: اضغط داخل المربع، استعمل الاختصار، واحكي",
  listening: "عم اسمعك", processing: "عم يكتب", idle: "جاهز",
  recent: "آخر ما كتبت", noRecent: "أول شي بتحكيه رح يظهر هون.", seeAll: "كل السجل",
  model: "النموذج", device: "بيشتغل على", mic: "الميكروفون", lastRun: "آخر مرة",
  engineOff: "المحرّك مطفي، بيشتغل لحاله أول ما تحكي", engineLoading: "عم يجهّز المحرّك", engineReady: "المحرّك جاهز", engineFailed: "المحرّك ما اشتغل",
  defaultMic: "الافتراضي بويندوز", noModel: "ما في نموذج", start: "ابدأ التسجيل", stop: "أوقف التسجيل",
  conflict: "الاختصار {k} محجوز لبرنامج تاني. اختار غيره من الإعدادات.",
  speech: "{a} ث صوت", ready: "النص جهز بعد {l} مللي ثانية",
  savedTitle: "الوقت الذي وفرته",
  savedEmpty: "أول ما تحكي، منحسب الوقت اللي كنت رح تقضيه لو كتبت نفس الكلام بإيدك.",
  savedNote: "مقابل الكتابة بإيدك بمتوسط 40 كلمة بالدقيقة، وبعد خصم وقت الحكي.",
  savedWords: "{n} كلمة بالصوت",
  savedOneSec: "1 ثانية", savedTwoSec: "ثانيتين", savedSecs: "{n} ثواني", savedSecMany: "{n} ثانية",
  savedOneMin: "1 دقيقة", savedTwoMin: "دقيقتين", savedMins: "{n} دقائق", savedMinMany: "{n} دقيقة",
  savedOneHour: "1 ساعة", savedTwoHour: "ساعتين", savedHours: "{n} ساعات", savedHourMany: "{n} ساعة", savedAnd: "و",

  searchHistory: "دوّر بالسجل", copy: "نسخ", copied: "انتسخ", delete: "حذف", deleteAll: "حذف السجل كله", sureDeleteAll: "متأكد؟ اضغط كمان مرة",
  noResults: "ما لقيت شي بهالكلمات.", historyOff: "السجل مطفي. فيك تشغّله من الإعدادات.",

  modelsIntro: "كل نموذج بيشتغل على جهازك بدون إنترنت. الرقم هو نسبة الخطأ بالكلمات على اختبار عربي مفتوح: الأقل أدق.",
  autoModel: "اختيار تلقائي", autoModelNote: "الأدق من بين المنزّلين اللي جهازك بيقدر عليه بسرعة.",
  tierPerformance: "سريع وخفيف. لكل جهاز، حتى بدون كرت شاشة.", tierBalanced: "الأدق بالعربي واللهجات بحجم معقول.",
  tierAccuracy: "نفس الدقة العالية بأقل ضغط للنموذج. لكرت شاشة 4 غيغا وفوق.", tierAlternative: "بديل برخصة Apache مفتوحة بالكامل.", tierCustom: "ملف لقيناه على جهازك.",
  wer: "خطأ", memory: "ذاكرة", size: "حجم", download: "تنزيل", cancel: "إلغاء", pause: "إيقاف مؤقت", resume: "كمّل", paused: "موقّف مؤقتاً", sureCancel: "بينمسح اللي نزل. متأكد؟", use: "استعمله", inUse: "مستعمل", installed: "موجود", from: "من {s}",
  left: "باقي {t}", heavy: "أكبر من ذاكرة كرت الشاشة، رح يكون بطيء.",
  errNetwork: "انقطع الاتصال. اضغط «كمّل» وبيتابع من وين وقف.", errDisk: "ما قدرت اكتب عالقرص. تأكد من المساحة.", errCorrupt: "الملف وصل تالف وانحذف. جرّب مرة تانية.",
  license: "الرخصة", sureDelete: "اضغط كمان مرة للحذف",
  communityNote: "رخصة هالنموذج بتسمح بالاستعمال الشخصي وبالتجاري المحدود للشركات الصغيرة.",

  dictIntro: "الأسماء والمصطلحات اللي بتستعملها. النموذج بيشوفها قبل ما يكتب، فبيتعرّف عليها أحسن.",
  term: "كيف تنكتب", heard: "كيف ممكن ينسمع غلط (اختياري، بينهم فاصلة)", add: "أضف", noTerms: "أضف أول كلمة، مثلاً: VS Code أو اسم مشروعك.",
  termPh: "React Query", heardPh: "رياكت كويري",

  sGeneral: "عام", sAudio: "الصوت", sShortcuts: "الاختصارات", sText: "الكتابة", sPerf: "الأداء والبطارية", sLook: "المظهر", sPrivacy: "الخصوصية", sAbout: "عن صوت",
  uiLang: "لغة الواجهة", autostart: "شغّله مع ويندوز", autostartNote: "بيفتح بالخلفية جنب الساعة، بدون نافذة.",
  micGain: "تقوية الصوت", testMic: "اختبر الميكروفون", testing: "احكي هلق", micPrivacy: "افتح إعدادات الخصوصية بويندوز",
  hotkey: "اختصار التسجيل", hotkeyMode: "طريقة الاختصار", modeEnter: "بيبدأ بس، والإنهاء بزر القبول", modeSmart: "ذكي: ضغطة أو استمرار", modeToggle: "ضغطة تبدأ وضغطة توقف", modeHold: "استمرار الضغط",
  openHotkey: "فتح نافذة صوت", modeHotkey: "تبديل نمط الكتابة", pressKeys: "اضغط المفاتيح", none: "بدون", badKeys: "لازم يكون معه Ctrl أو Alt أو Win", taken: "محجوز لبرنامج تاني", sameKey: "مستعمل لشغلة تانية هون", submitKey: "خلّص واكتب النص", submitNote: "وقت التسجيل بس، وبعدها بيرجع المفتاح لتطبيقاتك.", cancelKey: "ألغِ التسجيل", cancelNote: "وقت التسجيل بس. ما بينكتب شي.", captureKeys: "الكيبورد كله للأداة وهي مفتوحة", captureKeysNote: "ولا زر بيوصل للبرنامج اللي ورا لحد ما ينكتب النص أو تلغي. بيضل شغّال: تبديل النوافذ والصوت وتصوير الشاشة.", clear: "إزالة",
  language: "لغة الكلام", langAr: "عربي فقط", langEn: "إنجليزي فقط", langAuto: "عربي وإنجليزي", langNote: "خلّيها على الاتنين. إذا ثبّتت لغة وحكيت بغيرها، النموذج ممكن يترجم بدل ما ينقل كلامك.",
  textMode: "نمط الكتابة", raw: "خام", rawNote: "متل ما طلع من النموذج.", clean: "مرتّب", cleanNote: "بيصلّح الفراغات وعلامات الترقيم. ما بيغيّر كلامك.",
  smart: "ذكي", smartNote: "مرتّب، وكمان بيفهم «سطر جديد» و«فاصلة» و«نقطة».",
  livePreview: "عرض النص وأنا عم احكي", livePreviewNote: "بيظهر بالويدجت. بيوقف لحاله على البطارية.",
  liveInsert: "اكتب كل جملة أول ما تخلص", liveInsertNote: "بدل ما ينكتب كله بالآخر.",
  insertMethod: "طريقة الإدراج", insAuto: "تلقائي", insType: "كتابة مباشرة", insPaste: "لصق مع إرجاع الحافظة", trailing: "فراغ بعد النص",
  engineDevice: "وين يشتغل النموذج", devAuto: "تلقائي (الأسرع المتاح)", devCpu: "المعالج فقط", threads: "أنوية المعالج", auto: "تلقائي",
  unload: "فرّغ النموذج من الذاكرة بعد", unAuto: "تلقائي (5 دقائق، دقيقة على البطارية)", unMin: "{n} دقيقة", unNever: "خلّيه محمّل دايماً", unloadNow: "فرّغه هلق",
  batterySaver: "توفير البطارية", batterySaverNote: "على البطارية: أنوية أقل، بدون عرض مباشر، وتفريغ أسرع.", batteryModel: "نموذج البطارية", sameModel: "نفس النموذج",
  liveUsage: "الاستهلاك هلق", app: "التطبيق", engine: "المحرّك", cpu: "معالج", ram: "ذاكرة", gpu: "كرت الشاشة", vram: "ذاكرة الكرت", off: "مطفي",
  bench: "قياس السرعة على جهازك", runBench: "قيس", running: "عم يقيس", bLoad: "تشغيل المحرّك من الصفر", bFirst: "أول جملة بعد التشغيل", bShort: "جملة {s} ثواني", bLong: "كلام {s} ثانية", faster: "أسرع من الكلام بـ {x} مرة", slower: "أبطأ من الكلام",
  theme: "الوضع", dark: "غامق", light: "فاتح", palette: "السمة", custom: "لونك", customPick: "اختار لون", waveShape: "شكل الموجة", showWidget: "شوفها عالشاشة",
  qashani: "قاشاني", nili: "نيلي", banafsaj: "بنفسج", ward: "ورد شامي", anbar: "عنبر", zaytoun: "زيتون", hibr: "حبر",
  silk: "حرير", pulse: "نبض", flow: "شريط", nuqta: "نقاط", kashida: "كشيدة", widget: "الويدجت", wFull: "مع النص", wCompact: "مختصر", resetPos: "رجّع مكانه للنص تحت",
  privacyLead: "صوتك ما بيطلع من جهازك.", privacyBody: "التسجيل بينقرا من الذاكرة وبينمحى أول ما يصير نص، وما بينحفظ كملف. صوت بيتصل بالإنترنت بس لما إنت تضغط تنزيل نموذج، من huggingface.co.",
  keepHistory: "احفظ السجل على جهازي", keepFor: "احتفظ فيه", days: "{n} يوم", forever: "للأبد", entries: "{n} نص، {b}", openFolder: "افتح المجلد", modelsAt: "مكان النماذج", dataAt: "مكان البيانات",
  aboutBody: "كتابة صوتية عربية محلية. المحرّك llama.cpp، والنماذج من Audar وQwen.", version: "الإصدار",

  welcome: "أهلاً فيك بصوت", welcomeBody: "ثلاث خطوات وبتصير تكتب بصوتك بأي تطبيق.", next: "التالي", back: "رجوع", finish: "خلصنا", skip: "بعدين",
  step1: "الميكروفون", step1b: "اختار الميكروفون واضغط اختبر. لازم الخط يتحرك مع صوتك.",
  step2: "النموذج", step2b: "هاد الدماغ اللي بيحوّل صوتك لنص. بيشتغل على جهازك.",
  step3: "جرّب", step3b: "اضغط داخل المربع، اضغط الاختصار، واحكي أي شي.",
  recommended: "مناسب لجهازك", foundModel: "لقيت نموذج موجود عندك، فيك تبلّش فيه فوراً.",
};

type Dict = Record<keyof typeof ar, string>;

const en: Dict = {
  home: "Home", history: "History", models: "Models", dictionary: "Dictionary", settings: "Settings", close: "Close", minimize: "Minimise", maximize: "Maximise",

  say: "You talk. SAWT types.",
  press: "Press", fromAnywhere: "in any app",
  hintEnter: "The shortcut only starts recording.",
  hintSmart: "Tap to start and tap to stop, or hold it while you talk.",
  hintToggle: "Tap to start, tap to stop.",
  hintHold: "Hold while you talk, let go when done.",
  hintSubmit: "“{k}” writes the text.", hintCancel: "“{k}” cancels.",
  tryHere: "Try it here: click inside, use the shortcut, and talk",
  listening: "Listening", processing: "Writing", idle: "Ready",
  recent: "Recent", noRecent: "The first thing you say will show up here.", seeAll: "Full history",
  model: "Model", device: "Runs on", mic: "Microphone", lastRun: "Last time",
  engineOff: "Engine is off, it starts when you talk", engineLoading: "Engine is starting", engineReady: "Engine is ready", engineFailed: "Engine did not start",
  defaultMic: "Windows default", noModel: "No model", start: "Start recording", stop: "Stop recording",
  conflict: "{k} is already used by another program. Pick a different one in Settings.",
  speech: "{a}s of speech", ready: "text ready {l} ms later",
  savedTitle: "Time you saved",
  savedEmpty: "The first time you talk, this counts the time you would have spent typing the same words.",
  savedNote: "Compared with typing at 40 words a minute, minus the time you spent talking.",
  savedWords: "{n} words by voice",
  savedOneSec: "1 second", savedTwoSec: "2 seconds", savedSecs: "{n} seconds", savedSecMany: "{n} seconds",
  savedOneMin: "1 minute", savedTwoMin: "2 minutes", savedMins: "{n} minutes", savedMinMany: "{n} minutes",
  savedOneHour: "1 hour", savedTwoHour: "2 hours", savedHours: "{n} hours", savedHourMany: "{n} hours", savedAnd: "and",

  searchHistory: "Search history", copy: "Copy", copied: "Copied", delete: "Delete", deleteAll: "Delete all history", sureDeleteAll: "Sure? Click again",
  noResults: "Nothing matches those words.", historyOff: "History is off. You can turn it on in Settings.",

  modelsIntro: "Every model runs on your device without internet. The figure is the word error rate on an open Arabic benchmark: lower is better.",
  autoModel: "Choose automatically", autoModelNote: "The most accurate installed model your device can run quickly.",
  tierPerformance: "Fast and light. For any device, even without a graphics card.", tierBalanced: "The most accurate for Arabic and dialects at a reasonable size.",
  tierAccuracy: "The same high accuracy with less compression. For 4 GB graphics cards and up.", tierAlternative: "An alternative under the fully open Apache licence.", tierCustom: "A file found on your device.",
  wer: "errors", memory: "memory", size: "size", download: "Download", cancel: "Cancel", pause: "Pause", resume: "Resume", paused: "Paused", sureCancel: "Deletes what arrived. Sure?", use: "Use this", inUse: "In use", installed: "Installed", from: "from {s}",
  left: "{t} left", heavy: "Larger than your graphics memory, it will be slow.",
  errNetwork: "Connection lost. Press Resume to continue where it stopped.", errDisk: "Could not write to disk. Check free space.", errCorrupt: "The file arrived damaged and was removed. Try again.",
  license: "Licence", sureDelete: "Click again to delete",
  communityNote: "This model's licence covers personal use and limited commercial use by small companies.",

  dictIntro: "Names and terms you use. The model sees them before it writes, so it recognises them better.",
  term: "Written as", heard: "Might be misheard as (optional, comma separated)", add: "Add", noTerms: "Add your first word, like VS Code or your project's name.",
  termPh: "React Query", heardPh: "react quarry",

  sGeneral: "General", sAudio: "Audio", sShortcuts: "Shortcuts", sText: "Writing", sPerf: "Performance and battery", sLook: "Appearance", sPrivacy: "Privacy", sAbout: "About",
  uiLang: "Interface language", autostart: "Start with Windows", autostartNote: "Opens quietly next to the clock, without a window.",
  micGain: "Microphone boost", testMic: "Test microphone", testing: "Say something", micPrivacy: "Open Windows privacy settings",
  hotkey: "Recording shortcut", hotkeyMode: "Shortcut behaviour", modeEnter: "Starts only, finish with the submit key", modeSmart: "Smart: tap or hold", modeToggle: "Tap to start, tap to stop", modeHold: "Hold to talk",
  openHotkey: "Open the SAWT window", modeHotkey: "Switch writing style", pressKeys: "Press keys", none: "None", badKeys: "Needs Ctrl, Alt or Win", taken: "Used by another program", sameKey: "Already used for something else here", submitKey: "Finish and write the text", submitNote: "Only while recording. Afterwards the key belongs to your apps again.", cancelKey: "Cancel the recording", cancelNote: "Only while recording. Nothing is written.", captureKeys: "Keyboard belongs to SAWT while it is open", captureKeysNote: "No key reaches the program behind until the text is written or you cancel. Switching windows, volume and screenshots keep working.", clear: "Remove",
  language: "Spoken language", langAr: "Arabic only", langEn: "English only", langAuto: "Arabic and English", langNote: "Keep both. If you fix one language and speak the other, the model may translate instead of writing what you said.",
  textMode: "Writing style", raw: "Raw", rawNote: "Exactly what the model produced.", clean: "Clean", cleanNote: "Fixes spacing and punctuation. Never changes your words.",
  smart: "Smart", smartNote: "Clean, and also understands “new line” and “new paragraph”.",
  livePreview: "Show text while I talk", livePreviewNote: "Appears in the widget. Pauses itself on battery.",
  liveInsert: "Type each sentence as it finishes", liveInsertNote: "Instead of all at the end.",
  insertMethod: "Insertion method", insAuto: "Automatic", insType: "Type directly", insPaste: "Paste, then restore clipboard", trailing: "Space after the text",
  engineDevice: "Run the model on", devAuto: "Automatic (fastest available)", devCpu: "Processor only", threads: "Processor threads", auto: "Automatic",
  unload: "Free the model's memory after", unAuto: "Automatic (5 minutes, 1 on battery)", unMin: "{n} min", unNever: "Always keep it loaded", unloadNow: "Free it now",
  batterySaver: "Save battery", batterySaverNote: "On battery: fewer threads, no live text, memory freed sooner.", batteryModel: "Model on battery", sameModel: "Same model",
  liveUsage: "Usage right now", app: "App", engine: "Engine", cpu: "CPU", ram: "Memory", gpu: "GPU", vram: "GPU memory", off: "Off",
  bench: "Speed on your device", runBench: "Measure", running: "Measuring", bLoad: "Engine start from nothing", bFirst: "First sentence after start", bShort: "{s} second sentence", bLong: "{s} seconds of speech", faster: "{x}× faster than speech", slower: "slower than speech",
  theme: "Mode", dark: "Dark", light: "Light", palette: "Theme", custom: "Your colour", customPick: "Pick a colour", waveShape: "Wave shape", showWidget: "Show it on screen",
  qashani: "Glazed tile", nili: "Indigo", banafsaj: "Violet", ward: "Damask rose", anbar: "Amber", zaytoun: "Olive", hibr: "Ink",
  silk: "Silk", pulse: "Pulse", flow: "Trace", nuqta: "Dots", kashida: "Pen stroke", widget: "Widget", wFull: "With text", wCompact: "Compact", resetPos: "Move back to bottom centre",
  privacyLead: "Your voice never leaves this device.", privacyBody: "Recordings are read from memory and erased once they become text. They are never saved as files. SAWT only goes online when you press download on a model, from huggingface.co.",
  keepHistory: "Keep history on my device", keepFor: "Keep it for", days: "{n} days", forever: "Forever", entries: "{n} texts, {b}", openFolder: "Open folder", modelsAt: "Models folder", dataAt: "Data folder",
  aboutBody: "Local Arabic voice typing. Engine: llama.cpp. Models: Audar and Qwen.", version: "Version",

  welcome: "Welcome to SAWT", welcomeBody: "Three steps and you can type with your voice in any app.", next: "Next", back: "Back", finish: "Done", skip: "Later",
  step1: "Microphone", step1b: "Choose your microphone and press test. The line should move with your voice.",
  step2: "Model", step2b: "This is the brain that turns speech into text. It runs on your device.",
  step3: "Try it", step3b: "Click inside the box, press the shortcut, and say anything.",
  recommended: "Suits your device", foundModel: "Found a model you already have. You can start right away.",
};

export type Key = keyof typeof ar;
export type T = (k: Key, vars?: Record<string, string | number>) => string;

export function translator(lang: "ar" | "en"): T {
  const d = lang === "ar" ? ar : en;
  return (k, vars) => (vars ? d[k].replace(/\{(\w+)\}/g, (_, v: string) => String(vars[v] ?? "")) : d[k]);
}

export const Lang = createContext<T>(translator("ar"));
export const useT = () => useContext(Lang);
