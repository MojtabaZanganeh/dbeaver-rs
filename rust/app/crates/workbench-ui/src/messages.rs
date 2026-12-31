// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
//! Keys shared by English and Persian. Adding a label requires both translations.
pub type Label = (&'static str, &'static str);
pub const WORKSPACE: Label = ("SQL workspace", "فضای کار SQL");
pub const OPEN: Label = ("Open database", "باز کردن پایگاه داده");
pub const OPEN_HINT: Label = (
    "Open a SQLite file in read-only mode",
    "باز کردن فایل SQLite در حالت فقط‌خواندنی",
);
pub const SOURCE: Label = ("Database navigator", "پیمایش پایگاه داده");
pub const REFRESH: Label = ("Refresh schema", "به‌روزرسانی ساختار");
pub const SEARCH: Label = ("Find a table or view", "جست‌وجوی جدول یا نما");
pub const TABLES: Label = ("Tables", "جدول‌ها");
pub const VIEWS: Label = ("Views", "نماها");
pub const SHOW_COLUMNS: Label = ("Show columns", "نمایش ستون‌ها");
pub const PREVIEW: Label = (
    "View the first 100 rows in a new tab",
    "نمایش ۱۰۰ ردیف نخست در زبانهٔ جدید",
);
pub const NONE: Label = ("No matches", "موردی پیدا نشد");
pub const EMPTY: Label = ("No tables or views", "جدول یا نمایی وجود ندارد");
pub const DEMO: Label = ("Sample database", "پایگاه دادهٔ نمونه");
pub const DEMO_NOTE: Label = (
    "Changes live in memory until you switch databases, reset or quit.",
    "تغییرات تا زمان تعویض پایگاه داده، بازنشانی یا خروج در حافظه می‌مانند.",
);
pub const FILE_NOTE: Label = (
    "This file is open in read-only mode.",
    "این فایل در حالت فقط‌خواندنی باز شده است.",
);
pub const RESET: Label = ("Reset sample", "بازنشانی نمونه");
pub const TO_DEMO: Label = ("Use sample database", "استفاده از پایگاه نمونه");
pub const RESET_PROMPT: Label = (
    "Discard changes to the in-memory sample and start again? Your SQL tabs stay open.",
    "تغییرات ذخیره‌نشدهٔ پایگاه نمونه پاک شود؟ زبانه‌های SQL باز می‌مانند.",
);
pub const OPEN_PROMPT: Label = (
    "Opening a file discards changes to the sample database. Keep going?",
    "با باز کردن فایل، تغییرات پایگاه نمونه پاک می‌شود. ادامه می‌دهید؟",
);
pub const NEW: Label = ("New SQL tab", "زبانهٔ جدید SQL");
pub const CLOSE: Label = ("Close SQL tab", "بستن زبانهٔ SQL");
pub const CLOSE_PROMPT: Label = ("Discard this SQL draft?", "این پیش‌نویس SQL حذف شود؟");
pub const EDITOR: Label = ("SQL editor", "ویرایشگر SQL");
pub const RUN: Label = ("Run query", "اجرای پرس‌وجو");
pub const RUN_HINT: Label = (
    "Run the selection or one SQL statement · Ctrl+Enter",
    "اجرای بخش انتخاب‌شده یا یک دستور SQL با Ctrl+Enter",
);
pub const CANCEL: Label = ("Cancel query", "لغو پرس‌وجو");
pub const RUNNING: Label = ("Running query…", "در حال اجرای پرس‌وجو…");
pub const BUSY: Label = ("Working…", "در حال پردازش…");
pub const TIP: Label = (
    "Select a statement to run it on its own.",
    "برای اجرای یک دستور، همان بخش را انتخاب کنید.",
);
pub const QUERY: Label = ("Query", "پرس‌وجو");
pub const RESULT: Label = ("Results", "نتایج");
pub const FILTER: Label = ("Filter results", "فیلتر نتایج");
pub const EXPORT: Label = ("Export CSV", "خروجی CSV");
pub const EXPORTED: Label = ("CSV saved", "فایل CSV ذخیره شد");
pub const EXPORT_HINT: Label = (
    "Export all returned rows, including filtered rows",
    "ذخیرهٔ همهٔ ردیف‌های نتیجه، حتی ردیف‌های پنهان‌شده با فیلتر",
);
pub const EMPTY_RESULT: Label = ("No rows returned", "ردیفی برای نمایش وجود ندارد");
pub const RUN_FIRST: Label = (
    "Run a statement to view its results.",
    "برای دیدن نتیجه، یک دستور اجرا کنید.",
);
pub const ROWS: Label = ("rows", "ردیف");
pub const CHANGED: Label = ("rows affected", "ردیف تغییر کرد");
pub const COMPLETE: Label = ("Statement complete", "دستور اجرا شد");
pub const TRUNCATED: Label = (
    "Partial result • refine your query to export",
    "نتیجه ناقص است. برای خروجی گرفتن، پرس‌وجو را محدود کنید",
);
pub const FAILED: Label = ("Query failed", "اجرای پرس‌وجو ناموفق بود");
pub const READ_ONLY: Label = ("Read only", "فقط‌خواندنی");
pub const IN_MEMORY: Label = ("In memory", "در حافظه");
pub const DETAILS: Label = ("Row details", "جزئیات ردیف");
pub const DETAIL_TOGGLE: Label = ("Toggle row details", "نمایش یا پنهان کردن جزئیات ردیف");
pub const SELECT_ROW: Label = (
    "Select a row to inspect values.",
    "برای دیدن جزئیات، یک ردیف را انتخاب کنید.",
);
pub const EMPTY_STRING: Label = ("Empty string", "رشتهٔ خالی");
pub const EMPTY_BLOB: Label = ("Empty blob", "دادهٔ باینری خالی");
pub const LIGHT: Label = ("Switch to light theme", "فعال کردن تم روشن");
pub const DARK: Label = ("Switch to dark theme", "فعال کردن تم تیره");
pub const HIDE_NAV: Label = (
    "Toggle database navigator",
    "نمایش یا پنهان کردن پیمایش پایگاه داده",
);
pub const DISMISS: Label = ("Dismiss", "بستن");
pub const NEXT: Label = ("Next page", "صفحهٔ بعد");
pub const PREVIOUS: Label = ("Previous page", "صفحهٔ قبل");
pub const READY: Label = ("Ready", "آماده");
pub const ERROR: Label = ("Error", "خطا");
pub const LINES: Label = ("lines", "خط");

pub const MORE_DATABASES: Label = ("More database options", "گزینه‌های بیشتر پایگاه داده");
pub const CREATE_FILE: Label = ("Create SQLite database", "ساخت پایگاه دادهٔ SQLite");
pub const CREATE_NOTE: Label = (
    "Start with an empty local file.",
    "با یک فایل محلی خالی شروع کنید.",
);
pub const EDIT_FILE: Label = ("Open for editing", "باز کردن برای ویرایش");
pub const EDIT_NOTE: Label = (
    "Choose a SQLite file. Commit to save your edits.",
    "فایل SQLite را انتخاب کنید. برای ذخیره، تغییرات را ثبت کنید.",
);
pub const WRITABLE: Label = ("Read & write", "خواندن و نوشتن");
pub const WRITABLE_NOTE: Label = (
    "A write starts a transaction. Commit to save all changes or roll back to discard them.",
    "با اولین تغییر، تراکنش آغاز می‌شود. برای ذخیره، تغییرات را ثبت کنید و برای لغو، آن‌ها را برگردانید.",
);
pub const OPEN_TRANSACTION: Label = ("Transaction open", "تراکنش باز");
pub const SWITCH_LOCK: Label = (
    "Commit or roll back before changing databases.",
    "پیش از تغییر پایگاه داده، تراکنش را ثبت کنید یا برگردانید.",
);
pub const UNKNOWN_TRANSACTION: Label = ("Check transaction status", "بررسی وضعیت تراکنش");
pub const BEGIN: Label = ("Begin transaction", "شروع تراکنش");
pub const BEGIN_HINT: Label = (
    "Group changes from all tabs in one transaction",
    "تغییرات تمام زبانه‌ها را در یک تراکنش انجام دهید",
);
pub const COMMIT: Label = ("Commit", "ثبت تغییرات");
pub const COMMIT_HINT: Label = (
    "Save all changes in this transaction across all tabs",
    "ذخیرهٔ همهٔ تغییرات این تراکنش در تمام زبانه‌ها",
);
pub const ROLLBACK: Label = ("Roll back", "بازگردانی");
pub const ROLLBACK_HINT: Label = (
    "Discard changes in this transaction across all tabs",
    "لغو همهٔ تغییرات این تراکنش در تمام زبانه‌ها",
);
pub const COMMITTED: Label = ("Transaction committed", "تراکنش ثبت شد");
pub const ROLLED_BACK: Label = ("Transaction rolled back", "تراکنش بازگردانده شد");

pub const POSTGRES: Label = ("Connect to PostgreSQL", "اتصال به PostgreSQL");
pub const PG_DESC: Label = (
    "Browse a schema and run read-only queries.",
    "مرور ساختار و اجرای پرس‌وجوهای فقط‌خواندنی.",
);
pub const PG_NOTE: Label = (
    "Each SELECT runs in a separate read-only transaction. The navigator lists the current schema.",
    "هر دستور SELECT در یک تراکنش فقط‌خواندنی مجزا اجرا می‌شود. ساختار شِمای جاری در فهرست آمده است.",
);
pub const PG_PROMPT: Label = (
    "Connecting will discard changes to the sample database. Continue?",
    "با اتصال، تغییرات پایگاه نمونه پاک می‌شود. ادامه می‌دهید؟",
);
pub const PG_HOST: Label = ("Host", "میزبان");
pub const PG_PORT: Label = ("Port", "درگاه");
pub const PG_DATABASE: Label = ("Database", "پایگاه داده");
pub const PG_USER: Label = ("Username", "نام کاربری");
pub const PG_PASSWORD: Label = ("Password", "گذرواژه");
pub const PG_TLS: Label = (
    "TLS verifies the server certificate and host name.",
    "گواهی سرور و نام میزبان با TLS بررسی می‌شوند.",
);
pub const PG_PLAIN: Label = (
    "Allow an unencrypted local connection",
    "اجازهٔ اتصال محلی بدون رمزنگاری",
);
pub const PG_PLAIN_NOTE: Label = (
    "Only for numeric loopback addresses such as 127.0.0.1 or ::1.",
    "فقط برای نشانی‌های عددی محلی مانند 127.0.0.1 یا ::1.",
);
pub const PG_FAILED: Label = (
    "Connection failed. Check the server, credentials and TLS settings, then re-enter the password.",
    "اتصال برقرار نشد. سرور، اطلاعات ورود و تنظیمات TLS را بررسی و گذرواژه را دوباره وارد کنید.",
);
pub const PG_INVALID: Label = (
    "Enter a host, database, username and port from 1 to 65535.",
    "میزبان، پایگاه داده، نام کاربری و درگاه بین ۱ تا ۶۵۵۳۵ را وارد کنید.",
);
pub const PG_CONNECT: Label = ("Connect", "اتصال");
pub const PG_CONNECTING: Label = ("Connecting…", "در حال اتصال…");
pub const DIALOG_CANCEL: Label = ("Cancel", "انصراف");
pub const OPEN_SCRIPT: Label = ("Open SQL file · Ctrl+O", "باز کردن فایل SQL با Ctrl+O");
pub const SAVE_SCRIPT: Label = ("Save SQL as… · Ctrl+S", "ذخیرهٔ SQL با نام دیگر با Ctrl+S");
pub const SCRIPT_SAVED: Label = ("SQL file saved", "فایل SQL ذخیره شد");
pub const SCRIPT_CHANGED: Label = ("Unsaved changes", "تغییرات ذخیره‌نشده");
pub const PG_UNENCRYPTED: Label = (
    "TLS is disabled for this local connection.",
    "TLS برای این اتصال محلی غیرفعال است.",
);
pub const SORT_HINT: Label = (
    "Sort loaded rows: ascending, descending, original order",
    "مرتب‌سازی ردیف‌های بارگذاری‌شده: صعودی، نزولی، ترتیب اصلی",
);
pub const STRUCTURE: Label = ("Table structure", "ساختار جدول");

pub const PG_SCHEMA: Label = ("Schema", "شِما");
pub const DEFAULT_SEARCH_PATH: Label = ("Default search path", "مسیر جست‌وجوی پیش‌فرض");
pub const NO_ACTIVE_SCHEMA: Label = ("no active schema", "بدون شِمای فعال");
pub const SCHEMA_NOTE: Label = (
    "Selected schema precedes the default search path. System schemas are hidden.",
    "شِمای انتخابی پیش از مسیر پیش‌فرض جست‌وجو می‌شود. شِماهای سیستمی پنهان هستند.",
);
pub const SCHEMAS_TRUNCATED: Label = (
    "Showing the first 1,000 schemas. Additional schemas are not listed.",
    "۱۰۰۰ شِمای نخست نمایش داده شده است. شِماهای بیشتر در فهرست نیستند.",
);
