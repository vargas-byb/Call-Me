//! Ponte com o sistema: seletor de fotos/vídeos e abertura de mídia.
//!
//! No Android isso chama a `MainActivity` (Java) via JNI. No desktop (usado só
//! para desenvolvimento) o seletor não existe.

use std::sync::{Mutex, OnceLock};

use eframe::egui;

/// Resultado devolvido pela `MainActivity` depois que a pessoa escolhe um arquivo.
pub struct Picked {
    pub path: String,
    pub is_video: bool,
}

#[derive(Clone, Copy)]
pub enum PickMode {
    Image = 0,
    Video = 1,
}

static PICKED: Mutex<Option<Picked>> = Mutex::new(None);
static CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn set_context(ctx: egui::Context) {
    let _ = CTX.set(ctx);
}

static KEYBOARD_SHOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LAST_FOCUS: Mutex<Option<egui::Id>> = Mutex::new(None);

/// O que a pessoa digitou no teclado virtual desde o último quadro.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub enum ImeEvent {
    Text(String),
    Backspace,
    Enter,
}

/// Abre/fecha o teclado virtual do Android conforme há um campo de texto em foco,
/// e recomeça a leitura do texto quando o foco muda de campo.
pub fn sync_keyboard(want: bool, focus: Option<egui::Id>, tapped: bool) {
    use std::sync::atomic::Ordering;
    let changed_focus = match LAST_FOCUS.lock() {
        Ok(mut g) => {
            let changed = want && *g != focus;
            *g = if want { focus } else { None };
            changed
        }
        Err(_) => false,
    };
    let was = KEYBOARD_SHOWN.swap(want, Ordering::Relaxed);
    if was != want || changed_focus {
        let password = ["password", "delete_password"]
            .iter()
            .any(|id| focus == Some(egui::Id::NULL.with(id)));
        set_keyboard(want, password);
    } else if want && tapped {
        // A pessoa pode ter baixado o teclado; tocar no campo abre de novo.
        reshow_keyboard();
    }
}

/// O `winit` 0.30 ignora o texto que vem do teclado virtual do Android; por isso o
/// texto é lido aqui, direto do Android, e entregue ao egui como eventos.
pub fn poll_ime() -> Vec<ImeEvent> {
    poll_ime_impl()
}

#[cfg(target_os = "android")]
fn set_keyboard(show: bool, password: bool) {
    if let Some(app) = android::app() {
        if show {
            android::reset_ime(app, password);
            app.show_soft_input(true);
        } else {
            app.hide_soft_input(true);
        }
    }
}

#[cfg(target_os = "android")]
fn reshow_keyboard() {
    if let Some(app) = android::app() {
        app.show_soft_input(true);
    }
}

#[cfg(not(target_os = "android"))]
fn reshow_keyboard() {}

/// Manda o app para o fundo (botão voltar na tela inicial).
pub fn minimize() {
    #[cfg(target_os = "android")]
    android::minimize();
}

#[cfg(target_os = "android")]
fn poll_ime_impl() -> Vec<ImeEvent> {
    if !KEYBOARD_SHOWN.load(std::sync::atomic::Ordering::Relaxed) {
        return Vec::new();
    }
    match android::app() {
        Some(app) => android::read_ime(app),
        None => Vec::new(),
    }
}

#[cfg(not(target_os = "android"))]
fn set_keyboard(_show: bool, _password: bool) {}

#[cfg(not(target_os = "android"))]
fn poll_ime_impl() -> Vec<ImeEvent> {
    Vec::new()
}

pub fn take_picked() -> Option<Picked> {
    PICKED.lock().ok().and_then(|mut g| g.take())
}

#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn deliver(p: Picked) {
    if let Ok(mut g) = PICKED.lock() {
        *g = Some(p);
    }
    if let Some(ctx) = CTX.get() {
        ctx.request_repaint();
    }
}

// ---------------------------------------------------------------- Android --

#[cfg(target_os = "android")]
mod android {
    use super::*;
    use jni::{
        objects::{JObject, JString, JValue},
        sys::{jboolean, jobject},
        JNIEnv, JavaVM,
    };
    use winit::platform::android::activity::AndroidApp;

    static APP: OnceLock<AndroidApp> = OnceLock::new();

    pub fn set_app(app: AndroidApp) {
        let _ = APP.set(app);
    }

    pub fn app() -> Option<&'static AndroidApp> {
        APP.get()
    }

    static PASSWORD: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    static LAST_TEXT: Mutex<String> = Mutex::new(String::new());

    /// Texto de reserva no teclado: sem ele, apagar um texto que já estava no
    /// campo não gera mudança nenhuma. Termina em ". " para manter a maiúscula.
    fn padding() -> String {
        ". ".repeat(32)
    }

    /// Zera o texto guardado pelo teclado e configura o tipo de campo.
    pub fn reset_ime(app: &AndroidApp, password: bool) {
        PASSWORD.store(password, std::sync::atomic::Ordering::Relaxed);
        use winit::platform::android::activity::input::{
            ImeOptions, InputType, TextInputAction, TextInputState, TextSpan,
        };
        let kind = if password {
            InputType::TYPE_TEXT_VARIATION_PASSWORD
        } else {
            InputType::TYPE_TEXT_FLAG_CAP_SENTENCES
        };
        app.set_ime_editor_info(
            InputType::TYPE_CLASS_TEXT | kind | InputType::TYPE_TEXT_FLAG_NO_SUGGESTIONS,
            TextInputAction::Unspecified,
            ImeOptions::empty(),
        );
        let text = padding();
        let end = text.len();
        app.set_text_input_state(TextInputState {
            text: text.clone(),
            selection: TextSpan { start: end, end },
            compose_region: None,
        });
        if let Ok(mut g) = LAST_TEXT.lock() {
            *g = text;
        }
    }

    /// Compara o texto atual do teclado com o do quadro anterior.
    pub fn read_ime(app: &AndroidApp) -> Vec<ImeEvent> {
        let state = app.text_input_state();
        let Ok(mut last) = LAST_TEXT.lock() else {
            return Vec::new();
        };
        if state.text == *last {
            return Vec::new();
        }
        if state.text.is_empty() {
            drop(last);
            reset_ime(app, PASSWORD.load(std::sync::atomic::Ordering::Relaxed));
            return Vec::new();
        }
        let old: Vec<char> = last.chars().collect();
        let new: Vec<char> = state.text.chars().collect();
        let common = old.iter().zip(new.iter()).take_while(|(a, b)| a == b).count();
        let mut out = Vec::new();
        for _ in common..old.len() {
            out.push(ImeEvent::Backspace);
        }
        let mut added = String::new();
        let mut saw_enter = false;
        for c in &new[common..] {
            if *c == '\n' {
                if !added.is_empty() {
                    out.push(ImeEvent::Text(std::mem::take(&mut added)));
                }
                out.push(ImeEvent::Enter);
                saw_enter = true;
            } else {
                added.push(*c);
            }
        }
        if !added.is_empty() {
            out.push(ImeEvent::Text(added));
        }
        let running_out = new.len() < 16;
        *last = state.text;
        drop(last);
        if saw_enter || running_out {
            reset_ime(app, PASSWORD.load(std::sync::atomic::Ordering::Relaxed));
        }
        out
    }

    fn with_activity<R>(
        f: impl FnOnce(&mut JNIEnv, &JObject) -> jni::errors::Result<R>,
    ) -> Result<R, String> {
        let app = APP.get().ok_or("aplicativo Android ainda não iniciou")?;
        let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr() as *mut jni::sys::JavaVM) }
            .map_err(|e| e.to_string())?;
        let mut env = vm.attach_current_thread().map_err(|e| e.to_string())?;
        let activity = unsafe { JObject::from_raw(app.activity_as_ptr() as jobject) };
        let res = f(&mut env, &activity);
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_describe();
            let _ = env.exception_clear();
            return Err("erro ao chamar o Android".into());
        }
        res.map_err(|e| e.to_string())
    }

    pub fn minimize() {
        let res = with_activity(|env, activity| {
            env.call_method(activity, "moveTaskToBack", "(Z)Z", &[JValue::Bool(1)])
                .map(|_| ())
        });
        if let Err(e) = res {
            log::warn!("{e}");
        }
    }

    pub fn request_pick(mode: PickMode, square: bool) -> Result<(), String> {
        with_activity(|env, activity| {
            env.call_method(
                activity,
                "pickMedia",
                "(IZ)V",
                &[JValue::Int(mode as i32), JValue::Bool(square as jboolean)],
            )
            .map(|_| ())
        })
    }

    pub fn open_media(path: &str, is_video: bool) -> Result<(), String> {
        with_activity(|env, activity| {
            let p = env.new_string(path)?;
            let mime = env.new_string(if is_video { "video/*" } else { "image/*" })?;
            env.call_method(
                activity,
                "openMedia",
                "(Ljava/lang/String;Ljava/lang/String;)V",
                &[JValue::Object(&p), JValue::Object(&mime)],
            )
            .map(|_| ())
        })
    }

    pub fn start_recording(path: &str) -> Result<(), String> {
        let mut ok = false;
        with_activity(|env, activity| {
            let p = env.new_string(path)?;
            ok = env
                .call_method(activity, "startRecording", "(Ljava/lang/String;)Z", &[JValue::Object(&p)])?
                .z()?;
            Ok(())
        })?;
        if ok {
            Ok(())
        } else {
            Err("Permita o uso do microfone e toque de novo.".into())
        }
    }

    pub fn stop_recording() -> bool {
        let mut ok = false;
        let res = with_activity(|env, activity| {
            ok = env.call_method(activity, "stopRecording", "()Z", &[])?.z()?;
            Ok(())
        });
        res.is_ok() && ok
    }

    pub fn play_audio(path: &str) {
        let res = with_activity(|env, activity| {
            let p = env.new_string(path)?;
            env.call_method(activity, "playAudio", "(Ljava/lang/String;)V", &[JValue::Object(&p)])
                .map(|_| ())
        });
        if let Err(e) = res {
            log::warn!("{e}");
        }
    }

    pub fn stop_audio() {
        let res = with_activity(|env, activity| env.call_method(activity, "stopAudio", "()V", &[]).map(|_| ()));
        if let Err(e) = res {
            log::warn!("{e}");
        }
    }

    /// Chamado pela `MainActivity` (Java) quando a mídia escolhida já foi copiada
    /// para a pasta do app.
    #[no_mangle]
    pub extern "system" fn Java_com_callme_app_MainActivity_nativeOnMediaPicked(
        mut env: JNIEnv,
        _this: JObject,
        path: JString,
        is_video: jboolean,
    ) {
        if let Ok(path) = env.get_string(&path) {
            deliver(Picked {
                path: path.into(),
                is_video: is_video != 0,
            });
        }
    }
}

#[cfg(target_os = "android")]
pub use android::{play_audio, set_app, start_recording, stop_audio, stop_recording};

#[cfg(target_os = "android")]
pub fn request_pick(mode: PickMode, square: bool) -> Result<(), String> {
    android::request_pick(mode, square)
}

#[cfg(target_os = "android")]
pub fn open_media(path: &str, is_video: bool) -> Result<(), String> {
    android::open_media(path, is_video)
}

// ---------------------------------------------------------------- Desktop --

#[cfg(not(target_os = "android"))]
pub fn request_pick(_mode: PickMode, _square: bool) -> Result<(), String> {
    Err("O seletor de fotos e vídeos só funciona no Android.".into())
}

#[cfg(not(target_os = "android"))]
pub fn open_media(_path: &str, _is_video: bool) -> Result<(), String> {
    Err("Abrir mídia só funciona no Android.".into())
}

#[cfg(not(target_os = "android"))]
pub fn start_recording(_path: &str) -> Result<(), String> {
    Err("Gravar áudio só funciona no Android.".into())
}

#[cfg(not(target_os = "android"))]
pub fn stop_recording() -> bool {
    false
}

#[cfg(not(target_os = "android"))]
pub fn play_audio(_path: &str) {}

#[cfg(not(target_os = "android"))]
pub fn stop_audio() {}
