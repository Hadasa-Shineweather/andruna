<div dir="rtl">

# דרישות מערכת

[English](../en/requirements.md) | [המדריך למשתמש](README.md)

| | דרישה |
| --- | --- |
| Windows | Windows 11 (גרסת build 22000 ומעלה). Windows 10 לא נתמכת; בגרסה ישנה יותר תוכנית ההתקנה נעצרת עם הודעה. |
| מעבד | 64 ביט: x64 (Intel או AMD) או ARM64. תוכנית התקנה אחת כוללת את שתיהן ומתקינה את מה שמתאים למעבד שלכם. |
| חשבון | חשבון משתמש רגיל. לא צריך הרשאות מנהל; Andruna מותקנת רק למשתמש שלכם. |
| מקום בדיסק | כ-245 MB להורדת תוכנית ההתקנה, וכ-615 MB אחרי ההתקנה (x64: 614 MB, ARM64: כ-600 MB), רובם סביבת הריצה והמסגרת של Android שמוכנות למחשב שלכם בזמן ההתקנה. כל אפליקציה צריכה מקום לחבילה שלה ולקוד המהודר שלה, לעיתים קרובות פי שניים או שלושה מגודל ה-APK. אנחנו ממליצים להשאיר לפחות 1 GB פנוי. |
| זיכרון | לפחות 8 GB של RAM; מומלץ 16 GB אם רוצים להריץ כמה אפליקציות לצד תוכנות אחרות. השירות של Andruna משתמש בכ-45 MB כשהוא רץ. מדידה על מחשב x64 עם אפליקציית בדיקה אחת: שירותי המערכת של Android והאפליקציה השתמשו יחד בכ-390 MB של זיכרון פרטי, וכל אפליקציה נוספת צפויה להוסיף כ-175 MB. לאפליקציה הזו לא היה חלון; אפליקציות עם חלונות צריכות יותר, והן עוד לא נמדדו. |
| גרפיקה | מעבד גרפי עם Direct3D 11. אפליקציות Android מציירות דרך Direct3D 11 בחלונות שלהן. |
| אינטרנט | Andruna עצמה לא צריכה חיבור. אפליקציות שתתקינו אולי כן. |
| שפות | עברית ואנגלית. Andruna מתאימה את עצמה לשפת התצוגה של Windows, או לשפה שבוחרים בהגדרות. |

שום חלק של Andruna לא רץ עד שפותחים את Andruna או אפליקציה. אחרי
שנפתחה אפליקציית Android, השירות של Andruna ושירותי המערכת של Android
ממשיכים לרוץ ברקע, גם אחרי שסוגרים את האפליקציה, עד שמתנתקים או מפעילים
מחדש את המחשב.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000).
Processor: installer/README.md; docs/spec/00-overview.md non-goals.
Per user: installer/README.md. Sizes: the signed release-candidate build of 2498431
(installer 243.4 MiB, x64 installed 613.7 MiB); ARM64: e2e.md "The
framework in the installer"; app example Binary Eye (e2e.md "Times"). 1 GB is a
suggestion, not a measurement. Memory: docs/plan/phase4/memory.md
(2026-12-01, x64, one app without a window); 8 GB and 16 GB are proposals
from it. Graphics: ADR 0029, 0085. Background: crates/andruna-sysd/src/activity.rs
and supervisor.rs (the system server is not stopped with the last app). -->

</div>
