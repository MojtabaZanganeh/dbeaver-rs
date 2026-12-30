// Copyright 2026 DBeaver RS contributors. Licensed under Apache-2.0.
pub struct Prompts {
    pub title: &'static str,
    pub busy: &'static str,
    pub transaction: &'static str,
    pub unsaved: &'static str,
    pub both: &'static str,
    pub create: &'static str,
    pub read: &'static str,
    pub edit: &'static str,
}
const EN: Prompts = Prompts {
    title: "DBeaver RS",
    busy: "A database operation is in progress. Finish or cancel it before closing the window.",
    transaction: "Roll back the open transaction and exit?",
    unsaved: "Discard your unsaved SQL drafts and exit?",
    both: "Roll back the transaction, discard unsaved SQL drafts, and exit?",
    create: "Create a new SQLite database",
    read: "Open SQLite for reading",
    edit: "Open SQLite for editing with manual commit",
};
const FA: Prompts = Prompts {
    title: "DBeaver RS",
    busy: "عملیات پایگاه داده در حال اجراست. پیش از خروج، آن را تمام یا لغو کنید.",
    transaction: "تغییرات تراکنش باز را برگردانیم و از برنامه خارج شویم؟",
    unsaved: "پیش‌نویس‌های ذخیره‌نشدهٔ SQL را کنار بگذاریم و از برنامه خارج شویم؟",
    both: "تغییرات تراکنش را برگردانیم، پیش‌نویس‌های ذخیره‌نشدهٔ SQL را کنار بگذاریم و از برنامه خارج شویم؟",
    create: "ساخت پایگاه دادهٔ جدید SQLite",
    read: "باز کردن SQLite برای خواندن",
    edit: "باز کردن SQLite برای ویرایش با ثبت دستی تغییرات",
};
pub fn language(persian: bool) -> &'static Prompts {
    if persian { &FA } else { &EN }
}
