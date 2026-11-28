//! Enlace dinámico perezoso con `libhunspell` (C API de `hunspell.h`).
//!
//! No añade dependencias de compilación ni cuesta tiempo en el arranque: la biblioteca compartida
//! del sistema (`libhunspell-1.7.so.0` o equivalentes) se abre con `dlopen` recién cuando se carga
//! el primer diccionario. Si falta en el sistema, el corrector se degrada con gracia y el analizador
//! de sintaxis sigue funcionando normalmente.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::Path;
use std::sync::OnceLock;

#[repr(C)]
struct Hunhandle {
    _private: [u8; 0],
}

type FnCreate = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut Hunhandle;
type FnDestroy = unsafe extern "C" fn(*mut Hunhandle);
type FnSpell = unsafe extern "C" fn(*mut Hunhandle, *const c_char) -> c_int;
type FnSuggest =
    unsafe extern "C" fn(*mut Hunhandle, *mut *mut *mut c_char, *const c_char) -> c_int;
type FnAdd = unsafe extern "C" fn(*mut Hunhandle, *const c_char) -> c_int;
type FnFreeList = unsafe extern "C" fn(*mut Hunhandle, *mut *mut *mut c_char, c_int);
type FnGetEncoding = unsafe extern "C" fn(*mut Hunhandle) -> *mut c_char;

const RTLD_LAZY: c_int = 1;
const RTLD_LOCAL: c_int = 0;

unsafe extern "C" {
    fn dlopen(filename: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
}

struct HunspellLib {
    create: FnCreate,
    destroy: FnDestroy,
    spell: FnSpell,
    suggest: FnSuggest,
    add: FnAdd,
    free_list: FnFreeList,
    get_encoding: FnGetEncoding,
}

// Los punteros a símbolos de la biblioteca compartida cargada para toda la vida del proceso son
// seguros de compartir entre hilos; cada `Hunhandle` individual no se comparte sin exclusión mutua.
unsafe impl Sync for HunspellLib {}
unsafe impl Send for HunspellLib {}

static LIB: OnceLock<Option<HunspellLib>> = OnceLock::new();

fn cargar_lib() -> Option<&'static HunspellLib> {
    LIB.get_or_init(|| {
        const NOMBRES: &[&[u8]] = &[
            b"libhunspell-1.7.so.0\0",
            b"libhunspell-1.7.so\0",
            b"libhunspell-1.6.so.0\0",
            b"libhunspell.so\0",
        ];
        for nombre in NOMBRES {
            let handle =
                unsafe { dlopen(nombre.as_ptr().cast::<c_char>(), RTLD_LAZY | RTLD_LOCAL) };
            if handle.is_null() {
                continue;
            }
            unsafe fn sym<T>(handle: *mut c_void, nombre: &[u8]) -> Option<T> {
                let ptr = unsafe { dlsym(handle, nombre.as_ptr().cast::<c_char>()) };
                if ptr.is_null() {
                    None
                } else {
                    Some(unsafe { std::mem::transmute_copy(&ptr) })
                }
            }
            let lib = unsafe {
                let Some(create) = sym::<FnCreate>(handle, b"Hunspell_create\0") else {
                    continue;
                };
                let Some(destroy) = sym::<FnDestroy>(handle, b"Hunspell_destroy\0") else {
                    continue;
                };
                let Some(spell) = sym::<FnSpell>(handle, b"Hunspell_spell\0") else {
                    continue;
                };
                let Some(suggest) = sym::<FnSuggest>(handle, b"Hunspell_suggest\0") else {
                    continue;
                };
                let Some(add) = sym::<FnAdd>(handle, b"Hunspell_add\0") else {
                    continue;
                };
                let Some(free_list) = sym::<FnFreeList>(handle, b"Hunspell_free_list\0") else {
                    continue;
                };
                let Some(get_encoding) =
                    sym::<FnGetEncoding>(handle, b"Hunspell_get_dic_encoding\0")
                else {
                    continue;
                };
                HunspellLib {
                    create,
                    destroy,
                    spell,
                    suggest,
                    add,
                    free_list,
                    get_encoding,
                }
            };
            return Some(lib);
        }
        None
    })
    .as_ref()
}

/// Indica si `libhunspell` está disponible en el sistema.
pub fn disponible() -> bool {
    cargar_lib().is_some()
}

/// Codificación interna declarada por el archivo `.aff` del diccionario.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Codificacion {
    Utf8,
    Iso8859_1,
    Iso8859_15,
}

impl Codificacion {
    fn desde(nombre: &str) -> Self {
        let up = nombre.trim().to_ascii_uppercase();
        if up == "ISO8859-1" || up == "ISO-8859-1" || up == "LATIN1" {
            Self::Iso8859_1
        } else if up == "ISO8859-15" || up == "ISO-8859-15" || up == "LATIN9" {
            Self::Iso8859_15
        } else {
            Self::Utf8
        }
    }

    fn codificar(self, texto: &str) -> Option<CString> {
        match self {
            Self::Utf8 => CString::new(texto).ok(),
            Self::Iso8859_1 => {
                let mut bytes = Vec::with_capacity(texto.len());
                for ch in texto.chars() {
                    let cp = ch as u32;
                    if cp == 0 || cp > 0xFF {
                        return None;
                    }
                    bytes.push(cp as u8);
                }
                CString::new(bytes).ok()
            }
            Self::Iso8859_15 => {
                let mut bytes = Vec::with_capacity(texto.len());
                for ch in texto.chars() {
                    let b = match ch {
                        '\0' => return None,
                        '€' => 0xA4,
                        'Š' => 0xA6,
                        'š' => 0xA8,
                        'Ž' => 0xB4,
                        'ž' => 0xB8,
                        'Œ' => 0xBC,
                        'œ' => 0xBD,
                        'Ÿ' => 0xBE,
                        c if (c as u32) <= 0xFF => c as u8,
                        _ => return None,
                    };
                    bytes.push(b);
                }
                CString::new(bytes).ok()
            }
        }
    }

    fn decodificar(self, bytes: &[u8]) -> String {
        match self {
            Self::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
            Self::Iso8859_1 => bytes.iter().map(|&b| char::from(b)).collect(),
            Self::Iso8859_15 => bytes
                .iter()
                .map(|&b| match b {
                    0xA4 => '€',
                    0xA6 => 'Š',
                    0xA8 => 'š',
                    0xB4 => 'Ž',
                    0xB8 => 'ž',
                    0xBC => 'Œ',
                    0xBD => 'œ',
                    0xBE => 'Ÿ',
                    other => char::from(other),
                })
                .collect(),
        }
    }
}

/// Instancia cargada de un diccionario Hunspell (`.aff` + `.dic`).
pub struct DiccionarioHunspell {
    lib: &'static HunspellLib,
    handle: *mut Hunhandle,
    codificacion: Codificacion,
    codigo: String,
}

// Seguro porque cada `DiccionarioHunspell` es dueño exclusivo de su `Hunhandle` y el acceso se
// sincroniza con `&mut` / `Mutex`.
unsafe impl Send for DiccionarioHunspell {}

impl Drop for DiccionarioHunspell {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            unsafe { (self.lib.destroy)(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

impl DiccionarioHunspell {
    /// Abre un diccionario Hunspell a partir de sus archivos `.aff` y `.dic`.
    pub fn abrir(codigo: &str, aff: &Path, dic: &Path) -> Option<Self> {
        let lib = cargar_lib()?;
        let aff_c = CString::new(aff.to_str()?).ok()?;
        let dic_c = CString::new(dic.to_str()?).ok()?;
        let handle = unsafe { (lib.create)(aff_c.as_ptr(), dic_c.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        let enc_ptr = unsafe { (lib.get_encoding)(handle) };
        let codificacion = if enc_ptr.is_null() {
            Codificacion::Utf8
        } else {
            let s = unsafe { CStr::from_ptr(enc_ptr) }.to_string_lossy();
            Codificacion::desde(&s)
        };
        Some(Self {
            lib,
            handle,
            codificacion,
            codigo: codigo.to_owned(),
        })
    }

    pub fn codigo(&self) -> &str {
        &self.codigo
    }

    /// Devuelve `true` si la palabra es válida en este diccionario.
    pub fn es_valida(&self, palabra: &str) -> bool {
        let Some(cstr) = self.codificacion.codificar(palabra) else {
            return false;
        };
        unsafe { (self.lib.spell)(self.handle, cstr.as_ptr()) != 0 }
    }

    /// Devuelve sugerencias ordenadas por Hunspell para una palabra desconocida.
    pub fn sugerir(&self, palabra: &str, max: usize) -> Vec<String> {
        let Some(cstr) = self.codificacion.codificar(palabra) else {
            return Vec::new();
        };
        let mut lista: *mut *mut c_char = std::ptr::null_mut();
        let n = unsafe { (self.lib.suggest)(self.handle, &mut lista, cstr.as_ptr()) };
        if n <= 0 || lista.is_null() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity((n as usize).min(max));
        let slice = unsafe { std::slice::from_raw_parts(lista, n as usize) };
        for &item in slice.iter().take(max) {
            if !item.is_null() {
                let bytes = unsafe { CStr::from_ptr(item).to_bytes() };
                out.push(self.codificacion.decodificar(bytes));
            }
        }
        unsafe { (self.lib.free_list)(self.handle, &mut lista, n) };
        out
    }

    /// Agrega una palabra en tiempo de ejecución a este diccionario en memoria.
    pub fn agregar_palabra(&mut self, palabra: &str) {
        if let Some(cstr) = self.codificacion.codificar(palabra) {
            unsafe {
                (self.lib.add)(self.handle, cstr.as_ptr());
            }
        }
    }
}
