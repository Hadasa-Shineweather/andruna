<div dir="rtl">

# מה עובד ומה עוד לא

[English](../en/status.md) | [המדריך למשתמש](README.md)

המצב של גרסה 0.1.0, התצוגה המקדימה, נכון ל-1 בדצמבר 2026. העמוד הזה נגזר
ממסמכי התכנון של הפרויקט, ולכל שורה יש מקור בהערה נסתרת. כשמסמך תכנון
משתנה, העמוד מתעדכן איתו.

## במשפט אחד

אפשר להתקין את Andruna, להתקין בה אפליקציות Android (הן נבדקות, עוברות
הידור למחשב שלכם ומקבלות קיצור בתפריט התחל) ולהסיר אותן, אבל **אפליקציות
Android עדיין לא מגיעות למסך**: ניסיון להפעיל אחת מסתיים בהודעה שלא ניתן
היה להפעיל אותה.

<!-- docs/plan/phase4/e2e.md, "What works end to end", steps 3 and 5;
docs/plan/phase3/app-sweep.md, "First results": 14 of 14 apps installed and
compiled, 0 of 14 reached onCreate, onResume or a first frame (before the
headless activity was merged). The installer's runtime does not include
the framework: .github/workflows/installer.yml stages art, angle, gles,
input. -->

בגרסאות הפיתוח, פעילות (activity) של אפליקציית בדיקה כבר מתחילה לרוץ
בתוך Andruna בלי חלון (השלב ש-Android קורא לו `onResume`), כששירותי
המערכת של Android רצים בתהליך מבודד משלהם. זה צעד בדרך לפתיחת
אפליקציות, אבל הוא לא חלק מהתצוגה המקדימה, כי מסגרת Android לא כלולה בה.

<!-- docs/plan/phase2/headless-activity.md "Verified" and "Numbers" (x64,
local runs, merge f43d40d). -->

## מה עובד

| תחום | מה אפשר לעשות |
| --- | --- |
| התקנת Andruna | תוכנית התקנה אחת למחשבי x64 ו-ARM64, למשתמש הנוכחי בלבד, בלי הרשאות מנהל. היא בוחרת לבד את הגרסה שמתאימה למעבד. |
| התקנת אפליקציות | קובצי `.apk` וחבילות מסוג `.apks`, `.xapk`, `.apkm` ו-`.zip` (לא מוצפנות). Andruna בודקת את החתימה של המפתח, מציגה לפני ההתקנה את השם, הסמל, הגרסה, האישור וההרשאות שהאפליקציה מבקשת, ומהדרת את האפליקציה למחשב שלכם. |
| תפריט התחל | כל אפליקציה מותקנת מקבלת קיצור משלה בתפריט התחל עם הסמל שלה, ורשומה ב"אפליקציות מותקנות" של Windows. |
| הסרת אפליקציות | מעמוד האפליקציה ב-Andruna, או מ"אפליקציות מותקנות" ב-Windows. אפשר לשמור את נתוני האפליקציה. |
| האפליקציה Andruna | ספרייה עם חיפוש, עמוד לכל אפליקציה, אבחון (כולל האופן שבו המפתחות של האפליקציות מוגנים במחשב הזה) והגדרות, בעברית ובאנגלית, בערכת נושא בהירה או כהה. |
| בידוד | כל תהליך של אפליקציה רץ ב-AppContainer משלו של Windows, מופרד מהקבצים שלכם ומאפליקציות אחרות. הגישה לרשת נקבעת לפי הרשאת האינטרנט של האפליקציה ב-Android ([פרטיות](privacy.md)). |
| תקלות | חלון קריסה שמסביר מה קרה, וקובץ דוח בעיה שאפשר לשמור ולצרף. |
| הסרת Andruna | הסרה נקייה ששואלת אם לשמור את האפליקציות ואת הנתונים שלהן. |

<!-- Installer: installer/README.md "What the installer does"; e2e.md steps 1
and 8, CI run 46259222311 on x64 and ARM64.
Formats and checks: docs/plan/phase2/pkg.md "Goals and status"; ui/README.md
"Install dialog".
Compilation: pkg.md "dex2oat at install"; e2e.md step 3.
Start menu and Installed apps: pkg.md; e2e.md step 3.
Removing apps: pkg.md "Uninstall", "Uninstall entry"; e2e.md step 7.
Manager pages: ui/README.md "Pages".
Isolation: docs/plan/phase2/app-lifecycle.md "What runs"; e2e.md step 5;
crates/andruna-sysd/src/appcontainer/mod.rs. Network: ADR 0100 and 0101,
crates/andruna-sysd/tests/appcontainer_network.rs. Key protection in
Diagnostics: docs/plan/phase4/keystore.md "Done".
Crash dialog and report: ui/README.md "Crash dialog", "Diagnostics".
Uninstall: installer/README.md; e2e.md steps 8 and 9. -->

## מה עוד לא עובד

| תחום | המצב בתצוגה המקדימה | מתוכנן |
| --- | --- | --- |
| **פתיחת אפליקציות Android** | הפעלת אפליקציה מציגה "לא ניתן היה להפעיל את האפליקציה ...", עם הסיבה: מסגרת Android עדיין לא חלק מהגרסה הזו. לא נפתח חלון של האפליקציה. | חלונות לאפליקציות (שלב 3 במפת הדרכים) |
| מגע, עכבר, מקלדת והקלדה בעברית באפליקציות | הצד של Windows קיים ונבדק, אבל אין עדיין אפליקציה שרצה ומקבלת את הקלט. | יחד עם חלונות האפליקציות |
| התראות, לוח העתקה ובחירת קבצים באפליקציות | הצד של Windows קיים ונבדק (התראות Windows, לוח ההעתקה של Windows, חלון הקבצים של Windows), וכך גם השירותים של Android להתראות, ללוח ההעתקה ולבחירת קבצים בגרסאות הפיתוח, אבל אין עדיין אפליקציה שרצה ומשתמשת בהם. | יחד עם חלונות האפליקציות |
| **שירותי Google** | אין. אפליקציות שצריכות את Google Play Services, כניסה עם חשבון Google או הודעות Push של Google לא יעבדו. | שלב 7 |
| **אפליקציות עם קוד מקורי (native)** | אפשר להתקין אפליקציות שכוללות ספריות מקוריות למעבד שלכם, אבל הקוד המקורי שלהן עוד לא רץ. אפליקציה שהקוד המקורי שלה מיועד רק למעבדים אחרים (למשל רק ל-ARM של 32 ביט) נדחית כבר בהתקנה. | שלב 5 |
| שמע, מצלמה, מיקום, חיישנים, Bluetooth, תצוגות אינטרנט | לא זמינים. | שלב 6 |
| התקדמות ההתקנה | בחלון ההתקנה אין סרגל התקדמות; כתוב בו שההתקנה יכולה להימשך דקה. | בהמשך |
| בעמוד האפליקציה: מחיקת נתונים, גודל חלון, מעבד גרפי | מופיעים כ"עדיין לא זמין בתצוגה המקדימה". | בהמשך |
| עדכון Andruna | אין עדכון אוטומטי. מתקינים גרסה חדשה מעל הקיימת; האפליקציות והנתונים נשמרים. | שלב 8 |
| התקנה מחדש מעל נתונים שנשמרו | אם הסרתם את Andruna ושמרתם את האפליקציות, ואז התקנתם אותה שוב, הקיצורים של האפליקציות בתפריט התחל לא נוצרים מחדש. | בהמשך |
| כלי פיתוח (`adb`) | לא זמינים. | בהמשך |

<!-- Opening apps: e2e.md step 5 ("the framework entry is not available:
framework.jar is not part of this runtime", andruna-launch exits 3);
crates/andruna-launch/res/strings.he.txt "host_failed"; app-sweep.md
"First results"; roadmap phases 2 and 3 exit criteria.
Input: docs/plan/phase3/compositor.md, input-framework.md "Not done".
Notifications: ui/README.md "Notifications"; ADR 0096 (merge 2a85b1e,
crates/andruna-sysd/tests/notification.rs). Clipboard and pickers:
docs/plan/phase4/clipboard-and-files.md "The Java side" (merge a55b96d)
and "Not done".
Google services: docs/spec/07-google-services.md; roadmap phase 7.
Native code: roadmap phase 5; crates/andruna-pkg/src/apk.rs (ABI policy).
Media and devices: roadmap phase 6.
Install progress: pkg.md "Not done / next".
App page: ui/README.md "App page"; ui/src/Andruna.Manager/Pages/AppPage.xaml.
Updates: roadmap phase 8. Reinstall: e2e.md "Not done / not verified".
adb: docs/spec/01-product.md P-40 (L). -->

## בעיות ידועות

- **התקנת Andruna יכולה להיות איטית כשיש אנטי-וירוס.** תוכנית ההתקנה של
  Andruna נמשכת לפעמים עד דקה במקום 10 עד 30 שניות, כנראה כי האנטי-וירוס
  סורק את הקבצים החדשים. ההתקנה מסתיימת, צריך רק לחכות. התקנה של אפליקציה
  נמשכת בדרך כלל כשנייה.
- **אזהרה על "מפרסם לא ידוע".** התצוגה המקדימה חתומה באישור של הפרויקט
  עצמו, ש-Windows לא מכירה. ייתכן ש-Windows SmartScreen יציג אזהרה לפני
  שתוכנית ההתקנה רצה. פרטים ב[התקנת Andruna](install.md).
- **חתימות.** Andruna בודקת חתימות APK מסוג v1, v2, v3 ו-v3.1. חתימות v4
  ומפתחות DSA עדיין לא נתמכים.
- **על אילו מחשבים זה נבדק.** גרסת x64 נבדקה על מחשב פיתוח ועל מכונות
  CI; גרסת ARM64 נבדקה רק על מכונות CI, לא על מחשב ARM64 פיזי.
- במדריך עדיין אין צילומי מסך.

<!-- Slow installs: e2e.md "Times"; app installs: pkg.md "Install time: no
directory renames" (main 6dc56d1). Certificate: installer/README.md "Signing". Signatures: pkg.md.
Tested machines: e2e.md "In CI on x64 and ARM64" and "Not done / not
verified". -->

</div>
