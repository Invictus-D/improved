#[cfg(target_os = "android")]
pub(super) fn clear_jni_exception(env: &mut jni::Env<'_>) {
    if env.exception_check() {
        env.exception_clear();
    }
}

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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            let jtext = env.new_string(text)?;
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("shareStatsReport"),
                    jni::jni_sig!("(Ljava/lang/String;)V"),
                    &[jni::objects::JValue::Object(&jtext)],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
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
        "importBackupTsv" => jni::jni_str!("importBackupTsv"),
        "requestNotificationPermissionDelayed" => {
            jni::jni_str!("requestNotificationPermissionDelayed")
        }
        "openExactAlarmSettings" => jni::jni_str!("openExactAlarmSettings"),
        "confirmRestoreBackup" => jni::jni_str!("confirmRestoreBackup"),
        "cancelRestoreBackup" => jni::jni_str!("cancelRestoreBackup"),
        "testReminder" => jni::jni_str!("testReminder"),
        _ => return,
    };
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(&*activity, jmethod, jni::jni_sig!("()V"), &[])
                .is_err()
            {
                clear_jni_exception(env);
            }
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn call_void_method(_: Option<&()>, _: &str) {}

#[cfg(target_os = "android")]
pub(super) fn call_set_app_icon(app: Option<&slint::android::AndroidApp>, index: i32) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("setAppIcon"),
                    jni::jni_sig!("(I)V"),
                    &[jni::objects::JValue::Int(index)],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn call_set_app_icon(_: Option<&()>, _: i32) {}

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
    let jmethod = match method {
        "setRemindersEnabled" => jni::jni_str!("setRemindersEnabled"),
        "setWaterRemindersEnabled" => jni::jni_str!("setWaterRemindersEnabled"),
        _ => return,
    };
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jmethod,
                    jni::jni_sig!("(Z)V"),
                    &[jni::objects::JValue::Bool(enabled)],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("setQuietHours"),
                    jni::jni_sig!("(ZII)V"),
                    &[
                        jni::objects::JValue::Bool(enabled),
                        jni::objects::JValue::Int(start_h.clamp(0, 23)),
                        jni::objects::JValue::Int(end_h.clamp(0, 23)),
                    ],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("setDailySummary"),
                    jni::jni_sig!("(ZI)V"),
                    &[
                        jni::objects::JValue::Bool(enabled),
                        jni::objects::JValue::Int(hour24.clamp(0, 23)),
                    ],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(
                &*activity,
                jni::jni_str!("getLastBackupLabel"),
                jni::jni_sig!("()Ljava/lang/String;"),
                &[],
            ) {
                Ok(val) => {
                    if let Ok(obj) = val.l() {
                        if !obj.is_null() {
                            let jstr = env.cast_local::<jni::objects::JString>(obj)?;
                            return Ok(jstr.to_string());
                        }
                    }
                }
                Err(_) => clear_jni_exception(env),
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
pub(super) fn get_android_utc_offset_secs(app: Option<&slint::android::AndroidApp>) -> Option<i64> {
    let app = app?;
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return None;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    vm.attach_current_thread(|env| -> jni::errors::Result<Option<i64>> {
        env.with_local_frame(4, |env| -> jni::errors::Result<Option<i64>> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(
                &*activity,
                jni::jni_str!("getUtcOffsetSeconds"),
                jni::jni_sig!("()I"),
                &[],
            ) {
                Ok(val) => Ok(val.i().ok().map(|secs| secs as i64)),
                Err(_) => {
                    clear_jni_exception(env);
                    Ok(None)
                }
            }
        })
    })
    .ok()
    .flatten()
}

#[cfg(not(target_os = "android"))]
pub(super) fn get_android_utc_offset_secs(_: Option<&()>) -> Option<i64> {
    None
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
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(
                &*activity,
                jni::jni_str!("isWeekStartSunday"),
                jni::jni_sig!("()Z"),
                &[],
            ) {
                Ok(val) => Ok(val.z().unwrap_or(false)),
                Err(_) => {
                    clear_jni_exception(env);
                    Ok(false)
                }
            }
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
            let result = match env.call_method(
                &*activity,
                jni::jni_str!("moveHabitReminder"),
                jni::jni_sig!("(II)Ljava/lang/String;"),
                &[
                    jni::objects::JValue::Int(id),
                    jni::objects::JValue::Int(minutes),
                ],
            ) {
                Ok(r) => r,
                Err(e) => {
                    clear_jni_exception(env);
                    return Err(e);
                }
            };
            let obj = match result.l() {
                Ok(o) => o,
                Err(e) => {
                    clear_jni_exception(env);
                    return Err(e);
                }
            };
            let message = match env.cast_local::<jni::objects::JString>(obj) {
                Ok(s) => s,
                Err(e) => {
                    clear_jni_exception(env);
                    return Err(e);
                }
            };
            Ok(message.to_string())
        })
    })
    .unwrap_or_else(|_: jni::errors::Error| unavailable())
}

#[cfg(target_os = "android")]
pub(super) fn consume_exact_alarm_prompt(app: Option<&slint::android::AndroidApp>) -> bool {
    let Some(app) = app else { return false };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return false;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<bool> {
        env.with_local_frame(4, |env| -> jni::errors::Result<bool> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(
                &*activity,
                jni::jni_str!("consumeExactAlarmPrompt"),
                jni::jni_sig!("()Z"),
                &[],
            ) {
                Ok(v) => v.z(),
                Err(_) => {
                    clear_jni_exception(env);
                    Ok(false)
                }
            }
        })
    });
    out.unwrap_or(false)
}

#[cfg(not(target_os = "android"))]
pub(super) fn consume_exact_alarm_prompt(_: Option<&()>) -> bool {
    false
}

#[cfg(target_os = "android")]
pub(super) fn consume_restore_prompt(app: Option<&slint::android::AndroidApp>) -> i32 {
    let Some(app) = app else { return -1 };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return -1;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
        env.with_local_frame(4, |env| -> jni::errors::Result<i32> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(
                &*activity,
                jni::jni_str!("consumeRestorePrompt"),
                jni::jni_sig!("()I"),
                &[],
            ) {
                Ok(v) => v.i(),
                Err(_) => {
                    clear_jni_exception(env);
                    Ok(-1)
                }
            }
        })
    });
    out.unwrap_or(-1)
}

#[cfg(not(target_os = "android"))]
pub(super) fn consume_restore_prompt(_: Option<&()>) -> i32 {
    -1
}

#[cfg(target_os = "android")]
fn call_int_getter(app: Option<&slint::android::AndroidApp>, name: &jni::strings::JNIStr) -> i32 {
    let Some(app) = app else { return -1 };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return -1;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let out = vm.attach_current_thread(|env| -> jni::errors::Result<i32> {
        env.with_local_frame(4, |env| -> jni::errors::Result<i32> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            match env.call_method(&*activity, name, jni::jni_sig!("()I"), &[]) {
                Ok(v) => v.i(),
                Err(_) => {
                    clear_jni_exception(env);
                    Ok(-1)
                }
            }
        })
    });
    out.unwrap_or(-1)
}

#[cfg(target_os = "android")]
pub(super) fn consume_lock_prompt(app: Option<&slint::android::AndroidApp>) -> i32 {
    call_int_getter(app, jni::jni_str!("consumeLockPrompt"))
}

#[cfg(not(target_os = "android"))]
pub(super) fn consume_lock_prompt(_: Option<&()>) -> i32 {
    -1
}

#[cfg(target_os = "android")]
pub(super) fn consume_vibration_prompt(app: Option<&slint::android::AndroidApp>) -> i32 {
    call_int_getter(app, jni::jni_str!("consumeVibrationPrompt"))
}

#[cfg(not(target_os = "android"))]
pub(super) fn consume_vibration_prompt(_: Option<&()>) -> i32 {
    -1
}

#[cfg(target_os = "android")]
pub(super) fn set_app_lock(app: Option<&slint::android::AndroidApp>, enable: bool) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("setAppLock"),
                    jni::jni_sig!("(Z)V"),
                    &[jni::objects::JValue::Bool(if enable { 1 } else { 0 })],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn set_app_lock(_: Option<&()>, _: bool) {}

#[cfg(target_os = "android")]
pub(super) fn set_vibration_duration(app: Option<&slint::android::AndroidApp>, ms: i32) {
    let Some(app) = app else { return };
    let vm_ptr = app.vm_as_ptr() as *mut jni::sys::JavaVM;
    let act_ptr = app.activity_as_ptr() as jni::sys::jobject;
    if vm_ptr.is_null() || act_ptr.is_null() {
        return;
    }
    let vm = unsafe { jni::JavaVM::from_raw(vm_ptr) };
    let _ = vm.attach_current_thread(|env| -> jni::errors::Result<()> {
        env.with_local_frame(4, |env| -> jni::errors::Result<()> {
            let activity = std::mem::ManuallyDrop::new(unsafe {
                jni::objects::JObject::from_raw(env, act_ptr)
            });
            if env
                .call_method(
                    &*activity,
                    jni::jni_str!("setVibrationDuration"),
                    jni::jni_sig!("(I)V"),
                    &[jni::objects::JValue::Int(ms)],
                )
                .is_err()
            {
                clear_jni_exception(env);
            }
            Ok(())
        })
    });
}

#[cfg(not(target_os = "android"))]
pub(super) fn set_vibration_duration(_: Option<&()>, _: i32) {}
