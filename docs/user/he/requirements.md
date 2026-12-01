<div dir="rtl">

# דרישות מערכת

[English](../en/requirements.md) | [המדריך למשתמש](README.md)

| | דרישה |
| --- | --- |
| Windows | Windows 11 (גרסת build 22000 ומעלה). Windows 10 לא נתמכת; בגרסה ישנה יותר תוכנית ההתקנה נעצרת עם הודעה. |
| מעבד | 64 ביט: x64 (Intel או AMD) או ARM64. תוכנית התקנה אחת כוללת את שתיהן ומתקינה את מה שמתאים למעבד שלכם. |
| חשבון | חשבון משתמש רגיל. לא צריך הרשאות מנהל; Andruna מותקנת רק למשתמש שלכם. |
| מקום בדיסק | כ-185 MB להורדת תוכנית ההתקנה, וכ-360 MB אחרי ההתקנה (x64: 358 MB, ARM64: 371 MB). כל אפליקציה צריכה מקום לחבילה שלה ולקוד המהודר שלה, לעיתים קרובות פי שניים או שלושה מגודל ה-APK. אנחנו ממליצים להשאיר לפחות 1 GB פנוי. |
| זיכרון | לפחות 8 GB של RAM; מומלץ 16 GB אם רוצים להריץ כמה אפליקציות לצד תוכנות אחרות. השירות של Andruna משתמש בכ-45 MB כשהוא רץ. מדידה על מחשב x64 עם אפליקציית בדיקה אחת: שירותי המערכת של Android והאפליקציה השתמשו יחד בכ-390 MB של זיכרון פרטי, וכל אפליקציה נוספת צפויה להוסיף כ-175 MB. לאפליקציות האלה לא היה חלון; אפליקציות עם חלונות יצטרכו יותר, והן עוד לא נמדדו. |
| גרפיקה | אפליקציות Android יציירו דרך Direct3D 11. התצוגה המקדימה עדיין לא פותחת חלונות של אפליקציות. |
| אינטרנט | Andruna עצמה לא צריכה חיבור. אפליקציות שתתקינו אולי כן. |
| שפות | עברית ואנגלית. Andruna מתאימה את עצמה לשפת התצוגה של Windows, או לשפה שבוחרים בהגדרות. |

כשאין אפליקציה פתוחה ואין חלון של Andruna פתוח, שום חלק של Andruna לא
רץ: השירות שלה נסגר מעצמו 30 שניות אחרי שהאפליקציה או החלון האחרונים
נסגרו.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000).
Processor: installer/README.md; docs/spec/00-overview.md non-goals.
Per user: installer/README.md. Sizes: docs/plan/phase4/e2e.md "In CI on x64
and ARM64"; app example Binary Eye (e2e.md "Times"). 1 GB is a
suggestion, not a measurement. Memory: docs/plan/phase4/memory.md
(2026-12-01, x64, one app without a window); 8 GB and 16 GB are proposals
from it. Graphics: ADR 0029. Idle stop: crates/andruna-sysd/src/lib.rs
DEFAULT_IDLE_TIMEOUT. -->

</div>
