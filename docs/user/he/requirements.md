<div dir="rtl">

# דרישות מערכת

[English](../en/requirements.md) | [המדריך למשתמש](README.md)

| | דרישה |
| --- | --- |
| Windows | Windows 11 (גרסת build 22000 ומעלה). Windows 10 לא נתמכת; בגרסה ישנה יותר תוכנית ההתקנה נעצרת עם הודעה. |
| מעבד | 64 ביט: x64 (Intel או AMD) או ARM64. תוכנית התקנה אחת כוללת את שתיהן ומתקינה את מה שמתאים למעבד שלכם. |
| חשבון | חשבון משתמש רגיל. לא צריך הרשאות מנהל; Andruna מותקנת רק למשתמש שלכם. |
| מקום בדיסק | כ-245 MB להורדת תוכנית ההתקנה, וכ-615 MB אחרי ההתקנה (x64: 614 MB, ARM64: כ-600 MB), רובם סביבת הריצה והמסגרת של Android שמוכנות למחשב שלכם בזמן ההתקנה (נמדד במועמד ההפצה הראשון; הגרסה הזו מוסיפה דפי אינטרנט וקוד מקומי וגדולה קצת יותר). כל אפליקציה צריכה מקום לחבילה שלה ולקוד המהודר שלה, לעיתים קרובות פי שניים או שלושה מגודל ה-APK. אנחנו ממליצים להשאיר לפחות 1 GB פנוי. |
| זיכרון | לפחות 8 GB של RAM; מומלץ 16 GB אם רוצים להריץ כמה אפליקציות לצד תוכנות אחרות. מדידה על מחשב x64 עם אפליקציות בחלונות שלהן: השירות של Andruna יחד עם שירותי המערכת של Android השתמשו בכ-180 MB של זיכרון פרטי, וכל אפליקציה עם החלון שלה בעוד כ-170 עד 200 MB (Notally, 2048), כך שאפליקציה פתוחה אחת הגיעה לכ-350 עד 375 MB. אפליקציות עם תמונות גדולות או משחקים משתמשות ביותר; זיכרון גרפי לא נכלל. |
| גרפיקה | מעבד גרפי עם Direct3D 11. אפליקציות Android מציירות דרך Direct3D 11 בחלונות שלהן. |
| דפי אינטרנט באפליקציות | Microsoft Edge WebView2 Runtime, שהוא חלק מ-Windows 11. |
| מיקרופון | לא חובה. אפליקציות מקליטות רק אחרי שאישרתם, ב-Andruna ובהגדרות הפרטיות של Windows. |
| אינטרנט | Andruna עצמה לא צריכה חיבור. אפליקציות שתתקינו אולי כן. |
| שפות | עברית ואנגלית. Andruna מתאימה את עצמה לשפת התצוגה של Windows, או לשפה שבוחרים בהגדרות. |

שום חלק של Andruna לא רץ עד שפותחים את Andruna או אפליקציה. אחרי שסוגרים
את אפליקציית Android האחרונה ואת האפליקציה Andruna, השירות של Andruna
ושירותי המערכת של Android ממשיכים לרוץ 45 שניות, כדי שאפליקציה שתיפתח
שוב תעלה מהר, ואז נעצרים מעצמם. כשהם עצורים, התראות שעון שאפליקציות
קבעו לא מופעלות.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000).
Processor: installer/README.md; docs/spec/00-overview.md non-goals.
Per user: installer/README.md. Sizes: the signed release-candidate build of 2498431
(installer 243.4 MiB, x64 installed 613.7 MiB); ARM64: e2e.md "The
framework in the installer"; app example Binary Eye (e2e.md "Times"). 1 GB is a
suggestion, not a measurement. Memory: docs/plan/phase4/memory.md "Apps with a window" (2026-12-02,
x64, one app 345 to 377 MiB private working set in all). Earlier:
(2026-12-01, x64, one app without a window); 8 GB and 16 GB are proposals
from it. Graphics: ADR 0029, 0085. Background: ADR 0132 (45 s after the last app
and client; the system server stops with sysd); alarms: ADR 0105. -->

</div>
