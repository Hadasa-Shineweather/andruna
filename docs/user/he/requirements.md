<div dir="rtl">

# דרישות מערכת

[English](../en/requirements.md) | [המדריך למשתמש](README.md)

| | דרישה |
| --- | --- |
| Windows | Windows 11 (גרסת build 22000 ומעלה). Windows 10 לא נתמכת; בגרסה ישנה יותר תוכנית ההתקנה נעצרת עם הודעה. |
| מעבד | 64 ביט: x64 (Intel או AMD) או ARM64. תוכנית התקנה אחת כוללת את שתיהן ומתקינה את מה שמתאים למעבד שלכם. |
| חשבון | חשבון משתמש רגיל. לא צריך הרשאות מנהל; Andruna מותקנת רק למשתמש שלכם. |
| מקום בדיסק | כ-185 MB להורדת תוכנית ההתקנה, וכ-360 MB אחרי ההתקנה (x64: 358 MB, ARM64: 371 MB). כל אפליקציה צריכה מקום לחבילה שלה ולקוד המהודר שלה, לעיתים קרובות פי שניים או שלושה מגודל ה-APK. אנחנו ממליצים להשאיר לפחות 1 GB פנוי. |
| זיכרון | עדיין לא נמדדה דרישת מינימום. תוכנית בדיקה קטנה שרצה ב-Andruna השתמשה בכ-80 MB של זיכרון פרטי. אנחנו ממליצים על 8 GB של RAM. |
| גרפיקה | אפליקציות Android יציירו דרך Direct3D 11. התצוגה המקדימה עדיין לא פותחת חלונות של אפליקציות. |
| אינטרנט | Andruna עצמה לא צריכה חיבור. אפליקציות שתתקינו אולי כן. |
| שפות | עברית ואנגלית. Andruna מתאימה את עצמה לשפת התצוגה של Windows, או לשפה שבוחרים בהגדרות. |

כשאין אפליקציה פתוחה ואין חלון של Andruna פתוח, שום חלק של Andruna לא
רץ: השירות שלה נסגר מעצמו 30 שניות אחרי שהאפליקציה או החלון האחרונים
נסגרו.

<!-- Windows 11 check: installer/andruna.nsi (${AtLeastBuild} 22000).
Processor: installer/README.md; docs/spec/00-overview.md non-goals.
Per user: installer/README.md. Sizes: docs/plan/phase4/e2e.md "In CI on x64
and ARM64"; app example Binary Eye (e2e.md "Times"). 1 GB and 8 GB are
suggestions, not measurements. Memory: docs/plan/phase2/app-lifecycle.md
"Numbers". Graphics: ADR 0029. Idle stop: crates/andruna-sysd/src/lib.rs
DEFAULT_IDLE_TIMEOUT. -->

</div>
