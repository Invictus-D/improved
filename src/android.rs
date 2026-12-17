#[cfg(target_os = "android")]
pub(super) fn share_stats_text(app: Option<&slint::android::AndroidApp>, text: &str) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(8, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jtext = env.new_string(text)?;
            let _ = env.call_method(
                &activity,
                jni::jni_str!("shareStatsReport"),
                jni::jni_sig!("(Ljava/lang/String;)V"),
                &[jni::objects::JValue::Object(&jtext)],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn share_stats_text(_: Option<&()>, _: &str) {}

#[cfg(target_os = "android")]
pub(super) fn call_void_method(app: Option<&slint::android::AndroidApp>, method: &str) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jmethod = match method {
                "ready" => jni::jni_str!("ready"),
                "lockOptions" => jni::jni_str!("lockOptions"),
                "vibrationOptions" => jni::jni_str!("vibrationOptions"),
                "refreshWidget" => jni::jni_str!("refreshWidget"),
                "resetAlarms" => jni::jni_str!("resetAlarms"),
                "finishAlarms" => jni::jni_str!("finishAlarms"),
                "saveFailed" => jni::jni_str!("saveFailed"),
                "autoBackupOptions" => jni::jni_str!("autoBackupOptions"),
                "readFailed" => jni::jni_str!("readFailed"),
                "clearReminderMoves" => jni::jni_str!("clearReminderMoves"),
                "refreshAlarms" => jni::jni_str!("refreshAlarms"),
                "exportBackupTsv" => jni::jni_str!("exportBackupTsv"),
                "shareBackupTsv" => jni::jni_str!("shareBackupTsv"),
                "requestNotificationPermissionDelayed" => {
                    jni::jni_str!("requestNotificationPermissionDelayed")
                }
                _ => jni::jni_str!("importBackupTsv"),
            };
            let _ = env.call_method(&activity, jmethod, jni::jni_sig!("()V"), &[]);
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn call_void_method(_: Option<&()>, _: &str) {}

#[cfg(target_os = "android")]
pub(super) fn set_android_reminder_flag(
    app: Option<&slint::android::AndroidApp>,
    method: &str,
    enabled: bool,
) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let jmethod = match method {
                "setRemindersEnabled" => jni::jni_str!("setRemindersEnabled"),
                _ => jni::jni_str!("setWaterRemindersEnabled"),
            };
            let _ = env.call_method(
                &activity,
                jmethod,
                jni::jni_sig!("(Z)V"),
                &[jni::objects::JValue::Bool(enabled)],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn set_android_reminder_flag(_: Option<&()>, _: &str, _: bool) {}

#[cfg(target_os = "android")]
pub(super) fn set_android_quiet_hours(
    app: Option<&slint::android::AndroidApp>,
    enabled: bool,
    start_h: i32,
    end_h: i32,
) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let _ = env.call_method(
                &activity,
                jni::jni_str!("setQuietHours"),
                jni::jni_sig!("(ZII)V"),
                &[
                    jni::objects::JValue::Bool(enabled),
                    jni::objects::JValue::Int(start_h.clamp(0, 23)),
                    jni::objects::JValue::Int(end_h.clamp(0, 23)),
                ],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn set_android_quiet_hours(_: Option<&()>, _: bool, _: i32, _: i32) {}

#[cfg(target_os = "android")]
pub(super) fn set_android_daily_summary(
    app: Option<&slint::android::AndroidApp>,
    enabled: bool,
    hour24: i32,
) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let _ = env.call_method(
                &activity,
                jni::jni_str!("setDailySummary"),
                jni::jni_sig!("(ZI)V"),
                &[
                    jni::objects::JValue::Bool(enabled),
                    jni::objects::JValue::Int(hour24.clamp(0, 23)),
                ],
            );
            std::mem::forget(activity);
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn set_android_daily_summary(_: Option<&()>, _: bool, _: i32) {}

#[cfg(target_os = "android")]
pub(super) fn get_android_last_backup(app: Option<&slint::android::AndroidApp>) -> String {
    let Some(app) = app else {
        return "No backup yet".to_string();
    };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return "No backup yet".to_string();
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<String> {
        env.with_local_frame(8, |env| -> jni::errors::Result<String> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("getLastBackupLabel"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(obj) = val.l() {
                    if !obj.is_null() {
                        let jstr = unsafe { jni::objects::JString::from_raw(env, obj.as_raw()) };
                        let s = jstr.to_string();
                        std::mem::forget(jstr);
                        return Ok(s);
                    }
                }
            }
            Ok("No backup yet".to_string())
        })
    });
    out.unwrap_or_else(|_| "No backup yet".to_string())
}

#[cfg(not(target_os = "android"))]
pub(super) fn get_android_last_backup(_: Option<&()>) -> String {
    "No backup yet".to_string()
}

#[cfg(target_os = "android")]
pub(super) fn get_android_utc_offset_secs(app: Option<&slint::android::AndroidApp>) -> i64 {
    let Some(app) = app else { return 19_800 };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return 19_800;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<i64> {
        env.with_local_frame(4, |env| -> jni::errors::Result<i64> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("getUtcOffsetSeconds"),
                jni::jni_sig!("()I"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(secs) = val.i() {
                    return Ok(secs as i64);
                }
            }
            Ok(19_800)
        })
    });
    out.unwrap_or(19_800)
}

#[cfg(not(target_os = "android"))]
pub(super) fn get_android_utc_offset_secs(_: Option<&()>) -> i64 {
    19_800
}

#[cfg(target_os = "android")]
pub(super) fn get_android_week_start_sun(app: Option<&slint::android::AndroidApp>) -> bool {
    let Some(app) = app else { return false };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return false;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        env.with_local_frame(4, |env| -> jni::errors::Result<bool> {
            let activity = unsafe { jni::objects::JObject::from_raw(env, act_ptr) };
            let res = env.call_method(
                &activity,
                jni::jni_str!("isWeekStartSunday"),
                jni::jni_sig!("()Z"),
                &[],
            );
            std::mem::forget(activity);
            if let Ok(val) = res {
                if let Ok(b) = val.z() {
                    return Ok(b);
                }
            }
            Ok(false)
        })
    });
    out.unwrap_or(false)
}

#[cfg(not(target_os = "android"))]
pub(super) fn get_android_week_start_sun(_: Option<&()>) -> bool {
    false
}

#[cfg(target_os = "android")]
pub(super) fn move_reminder(
    app: Option<&slint::android::AndroidApp>,
    id: i32,
    minutes: i32,
) -> String {
    let unavailable = || "Could not move this reminder.".to_string();
    let Some(app) = app else { return unavailable() };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return unavailable();
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    vm.attach_current_thread(|env| {
        env.with_local_frame(8, |env| -> jni::errors::Result<String> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            let result = env.call_method(
                &*activity,
                jni::jni_str!("moveHabitReminder"),
                jni::jni_sig!("(II)Ljava/lang/String;"),
                &[
                    jni::objects::JValue::Int(id),
                    jni::objects::JValue::Int(minutes),
                ],
            )?;
            let message = env.cast_local::<jni::objects::JString>(result.l()?)?;
            Ok(message.to_string())
        })
    })
    .unwrap_or_else(|_: jni::errors::Error| unavailable())
}
