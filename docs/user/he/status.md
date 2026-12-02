<div dir="rtl">

# מה עובד ומה עוד לא

[English](../en/status.md) | [המדריך למשתמש](README.md)

המצב של גרסה 0.1.0, התצוגה המקדימה, נכון ל-2 בדצמבר 2026. העמוד הזה נגזר
ממסמכי התכנון של הפרויקט, ולכל שורה יש מקור בהערה נסתרת. כשמסמך תכנון
משתנה, העמוד מתעדכן איתו.

## במשפט אחד

אפשר להתקין את Andruna, להתקין בה אפליקציות Android ולפתוח אותן: כל
אפליקציה רצה בחלון משלה על שולחן העבודה, מבודדת מהקבצים שלכם ומאפליקציות
אחרות. הרבה אפליקציות קוד פתוח פשוטות עובדות; אפליקציות שצריכות את
שירותי Google, קול, מצלמה, דפי אינטרנט בתוך האפליקציה או קוד מקומי
(native) עדיין לא.

<!-- Installed product: docs/plan/phase4/e2e.md "The framework in the
installer" (installer workflow run 46730768625: an installed Andruna starts
framework apps through the system server, x64 and ARM64); the release
build of this preview checked with a real F-Droid app reaching its first
frame (docs/release/preview-checklist.md, R5 footnote). Windows: ADR 0085,
0086 (merge 2b48840). -->

## אפליקציות שבדקנו

אנחנו בודקים את Andruna עם 14 אפליקציות קוד פתוח מ-F-Droid שאין בהן קוד
מקומי. בבדיקה האחרונה 13 מהן פתחו חלון, רצו, והמשיכו לרוץ אחרי הקשה,
משיכה והקלדת טקסט:

| אפליקציה | מה היא |
| --- | --- |
| Editor | עורך טקסט |
| Notally | פתקים ורשימות |
| ArityCalc | מחשבון עם גרפים |
| Flowit | משחק חשיבה |
| 2048 (Privacy Friendly) | משחק חשיבה |
| AnDraw | ציור |
| Pocket Paint | ציור |
| Activity Launcher | מציגה את הפעילויות של האפליקציות המותקנות |
| Coffee | משאירה את המסך דולק |
| FOSDEM Companion | לוח זמנים של כנס |
| Currency | שערי מטבע (מורידה אותם מהאינטרנט) |
| Giant Stopwatch | שעון עצר |
| Teyin | מנהל קבצים |

Diary לא נפתחת: היא צריכה תצוגת אינטרנט בתוך האפליקציה, שאין בתצוגה
המקדימה הזו. "רצה ושורדת קלט" לא אומר שכל האפשרויות של האפליקציות האלה
נוסו; ראו את הבעיות הידועות בהמשך.

<!-- docs/plan/phase3/app-sweep.md, "Interaction smoke run 2" (13 of 14
reach onResume, draw their window, run 8 s and survive a tap, a stroke and
typing; 6 visibly respond) and "Merge check on farm outputs" (8abcccc:
every guest stage from the farm, same start results). The app list and
licenses: tests/app-sweep/apps.toml. -->

## מה עובד

| תחום | מה אפשר לעשות |
| --- | --- |
| התקנת Andruna | תוכנית התקנה אחת למחשבי x64 ו-ARM64, למשתמש הנוכחי בלבד, בלי הרשאות מנהל. היא בוחרת לבד את הגרסה שמתאימה למעבד, ומכינה בזמן ההתקנה את סביבת הריצה ואת מסגרת Android למחשב שלכם. |
| התקנת אפליקציות | קובצי `.apk` וחבילות מסוג `.apks`, `.xapk`, `.apkm` ו-`.zip` (לא מוצפנות). Andruna בודקת את החתימה של המפתח, מציגה לפני ההתקנה את השם, הסמל, הגרסה, האישור וההרשאות שהאפליקציה מבקשת, ומהדרת את האפליקציה למחשב שלכם. |
| פתיחת אפליקציות | מתפריט התחל או מהספרייה של Andruna. כל אפליקציה נפתחת בחלון משלה עם שורת כותרת. |
| חלונות של אפליקציות | אפשר לשנות את הגודל של כל חלון, להצמיד אותו לצד המסך ולהגדיל אותו למסך מלא. אפליקציות שתומכות בזה מתאימות את עצמן לגודל החדש; אפליקציות שלא תומכות שומרות על הפריסה שלהן, ממורכזת או מוקטנת. חלון חדש נפתח כברירת מחדל בגודל של טלפון לאורך; אפשר לבחור גודל אחר (טלפון או טאבלט, לאורך או לרוחב, או גדול) לכל האפליקציות או לכל אפליקציה בנפרד, בהגדרות של Andruna ובעמוד האפליקציה, ו-Andruna זוכרת איפה השארתם בפעם האחרונה את החלון של כל אפליקציה. |
| דו-שיח ותפריטים | חלונות דו-שיח, תפריטים קופצים ורשימות נפתחות של אפליקציה מופיעים בחלון שלה ומקבלים קלט. |
| משטחי וידאו וציור | אפליקציות שמציירות דרך `SurfaceView` או `TextureView` של Android (משחקים, אפליקציות ציור, תצוגות מקדימות) מציגות את התוכן שלהן בחלון. |
| קלט | עכבר, מגע, מקלדת והקלדת טקסט, כולל עברית בפריסת המקלדת של Windows. |
| התראות | ההתראות של אפליקציה מופיעות כהתראות של Windows; לחיצה על התראה פותחת את האפליקציה. הודעות קצרות ("טוסט") מופיעות כבועה בתחתית החלון של האפליקציה. |
| התראות שעון ועבודה מתוזמנת | אפליקציות יכולות לקבוע התראות שעון ולתזמן עבודה כל עוד Andruna רצה. |
| אינטרנט | אפליקציות עם הרשאת האינטרנט של Android יכולות לגשת לרשת, כולל HTTPS. |
| מפתחות של אפליקציות | אפליקציות יכולות לשמור מפתחות במאגר המפתחות של Android; Andruna מגינה עליהם בעזרת ה-TPM של המחשב, כשיש כזה. |
| לוח וקבצים | אפליקציות משתמשות בלוח של Windows, ויכולות לבקש מכם לבחור קובץ בחלון בחירת הקבצים של Windows. |
| תפריט התחל | כל אפליקציה מותקנת מקבלת קיצור משלה בתפריט התחל עם הסמל שלה, ורשומה ב"אפליקציות מותקנות" של Windows. |
| הסרת אפליקציות | מעמוד האפליקציה ב-Andruna, או מ"אפליקציות מותקנות" ב-Windows. אפשר לשמור את נתוני האפליקציה. גם ניקוי המטמון או הנתונים של אפליקציה נמצא בעמוד שלה. |
| האפליקציה Andruna | ספרייה עם חיפוש, עמוד אפליקציה, אבחון (כולל האופן שבו מפתחות של אפליקציות מוגנים במחשב הזה) והגדרות, באנגלית ובעברית, במצב בהיר ובמצב כהה. |
| בידוד | כל תהליך של אפליקציה רץ ב-AppContainer משלו של Windows, בנפרד מהקבצים שלכם ומאפליקציות אחרות. הגישה לרשת נקבעת לפי הרשאת האינטרנט של Android ([פרטיות](privacy.md)). |
| תקלות | חלון שמסביר מה קרה כשאפליקציה קורסת, וקובץ דיווח על בעיה שאפשר לשמור ולצרף. |
| הסרת Andruna | הסרה נקייה ששואלת אם לשמור את האפליקציות ואת הנתונים שלהן. |

<!-- Installer and runtime: installer/README.md; e2e.md "The framework in
the installer". Formats and checks: docs/plan/phase2/pkg.md; ui/README.md
"Install dialog".
Opening apps and windows: ADR 0085, 0086 (merge 2b48840); app-sweep.md
"Windowed sweep 1".
Resize: ADR 0110, merge 9f0040d; configuration changes on resize: merge
213432d. Window sizes: ADR 0109, merge 9f0040d.
Dialogs and popups: ADR 0108, merge 213432d.
SurfaceView and TextureView: ADR 0120, merges e561532 and ad32351.
Input: merge fe077da; app-sweep.md "Interaction smoke run".
Notifications and toasts: ADR 0096, crates/andruna-sysd/tests/notification.rs.
Alarms: ADR 0104, 0105, crates/andruna-sysd/tests/alarm.rs; jobscheduler:
app-sweep.md "Windowed sweep 2".
Internet: ADR 0095, 0100, 0101, 0111.
Keys: ADR 0091, merge a578efd.
Clipboard and file picker: ADR 0073, 0074, 0090,
docs/plan/phase4/clipboard-and-files.md.
Clear cache and data: merge 7a60ac4.
Isolation: crates/andruna-sysd/src/appcontainer/mod.rs; ADR 0100, 0101.
Crash dialog and report: ui/README.md. -->

## מה עוד לא עובד

| תחום | המצב בתצוגה המקדימה | מתוכנן |
| --- | --- | --- |
| **שירותי Google** | אין. אפליקציות שצריכות את שירותי Google Play, כניסה עם חשבון Google או הודעות דחיפה של Google לא יעבדו. | שלב 7 |
| **אפליקציות עם קוד מקומי** | אפשר להתקין אפליקציות שכוללות ספריות מקומיות למעבד שלכם, אבל הקוד המקומי שלהן עוד לא רץ, ולכן רובן לא ייפתחו. אפליקציה שהקוד המקומי שלה מתאים רק למעבדים אחרים (למשל רק ARM של 32 סיביות) נדחית בהתקנה. | שלב 5 |
| **קול** | אפליקציות רצות אבל לא משמיעות קול ולא מקליטות: Andruna מודיעה להן שאין התקן שמע. | שלב 6 |
| **תצוגות אינטרנט** | אפליקציות שמציגות דפי אינטרנט בתוך האפליקציה (WebView של Android) נעצרות כשהן מנסות. | שלב 6 |
| מצלמה, מיקום, חיישנים, Bluetooth | לא זמינים. | שלב 6 |
| התראות שעון כשהמחשב במצב שינה או כש-Andruna סגורה | התראת שעון לא מעירה מחשב ישן; התראה שהגיע זמנה בזמן השינה מופעלת כשהמחשב מתעורר. התראות שאפליקציות קבעו נשמרות רק כל עוד השירות של Andruna רץ: הן הולכות לאיבוד כשהוא נעצר, למשל כשאתם מתנתקים או מפעילים מחדש את המחשב. | בהמשך |
| בחירת מעבד גרפי | עמוד האפליקציה מציג "עדיין לא זמין בתצוגה המקדימה". | בהמשך |
| התקדמות ההתקנה | חלון ההתקנה לא מציג פס התקדמות; כתוב בו שההתקנה יכולה לקחת דקה. | בהמשך |
| עדכון Andruna | אין עדכונים אוטומטיים. מתקינים גרסה חדשה מעל הנוכחית; האפליקציות והנתונים נשמרים. | שלב 8 |
| התקנה מחדש מעל נתונים שנשמרו | אם מסירים את Andruna, שומרים את האפליקציות ומתקינים את Andruna שוב, הקיצורים של האפליקציות בתפריט התחל לא נוצרים מחדש. | בהמשך |
| כלי פיתוח (`adb`) | לא זמינים. | בהמשך |

<!-- Google services: docs/spec/07-google-services.md; roadmap phase 7.
Native code: roadmap phase 5; crates/andruna-pkg/src/apk.rs.
Sound: ADR 0106 (p6-audio-wasapi not merged at the time of writing).
WebView: app-sweep.md (Diary); p6-webview2 not merged at the time of
writing. Devices: roadmap phase 6. Alarms: ADR 0105 ("No wakeups").
GPU choice: ui/README.md "App page". Install progress: pkg.md.
Updates: roadmap phase 8. Reinstall: e2e.md "Not done / not verified".
adb: docs/spec/01-product.md P-40 (L). -->

## בעיות ידועות

- **חלק מהאפליקציות נפתחות לאט בפעם הראשונה.** פתיחת האפליקציה הראשונה
  אחרי שהשירותים של Android עלו לוקחת כמה שניות (כ-7 שניות בבדיקות
  שלנו); האפליקציות הבאות נפתחות תוך שנייה עד שתיים.
- **לא כל האפשרויות של האפליקציות שנבדקו נוסו.** הבדיקות שלנו פותחות כל
  אפליקציה, מקישות, מציירות ומקלידות; הן לא עוברות על כל המסכים. דווחו
  על מה שאתם מוצאים ([דיווח על בעיות](reporting-problems.md)).
- **התקנת Andruna יכולה להיות איטית כשיש אנטי-וירוס.** תוכנית ההתקנה
  יכולה לקחת עד דקה בזמן שהאנטי-וירוס סורק את הקבצים החדשים. התקנת
  אפליקציה לוקחת בדרך כלל כשנייה.
- **אזהרת "מפרסם לא ידוע".** התצוגה המקדימה חתומה באישור של הפרויקט עצמו,
  ש-Windows לא מכירה. ייתכן ש-SmartScreen של Windows יציג אזהרה לפני
  שתוכנית ההתקנה רצה. ראו [התקנת Andruna](install.md).
- **חתימות.** נבדקות חתימות APK בשיטות v1, v2, v3 ו-v3.1. שיטה v4 ומפתחות
  DSA עוד לא נתמכים.
- **מחשבים שנבדקו.** x64 נבדק במחשב פיתוח ובמחשבי CI; ARM64 רק במחשבי
  CI, לא במחשב ARM64 פיזי. בדיקות האפליקציות שלמעלה רצו על x64.
- במדריך הזה עדיין אין צילומי מסך.

<!-- Start times: app-sweep.md "Windowed sweep 1". Feature coverage:
app-sweep.md "Not done / next". Slow installs: e2e.md "Times".
Certificate: installer/README.md "Signing". Signatures: pkg.md.
Tested machines: e2e.md "In CI on x64 and ARM64"; app-sweep.md
"Not done / next". -->

</div>
