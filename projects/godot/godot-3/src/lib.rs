// Godot 3 predates GDExtension and has no maintained Rust bindings (`gdnative`
// is archived), so this is hand-rolled over the versioned GDNative C API. The
// function indices below only matter for correctness: Godot only ever appends
// to the tables, so they are stable across 3.x (taken from the Godot 3.6
// `gdnative_api_struct.gen.h`).

#![allow(
    non_snake_case,
    non_camel_case_types,
    dead_code,
    clippy::missing_safety_doc
)]

use std::ffi::{c_char, c_void, CString};
use std::sync::{Arc, OnceLock};

use everyone_library::{Client, Event, PetRender};

const CORE_HEADER_SIZE: usize = 40;
const EXT_HEADER_SIZE: usize = 24;
const EXT_TYPE_NATIVESCRIPT: u32 = 1;

const FN_VARIANT_NEW_NIL: usize = 509;
const FN_VARIANT_NEW_BOOL: usize = 510;
const FN_VARIANT_NEW_INT: usize = 512;
const FN_VARIANT_NEW_REAL: usize = 513;
const FN_VARIANT_NEW_STRING: usize = 514;
const FN_VARIANT_NEW_VECTOR3: usize = 517;
const FN_VARIANT_NEW_QUAT: usize = 520;
const FN_VARIANT_NEW_DICTIONARY: usize = 528;
const FN_VARIANT_AS_BOOL: usize = 537;
const FN_VARIANT_AS_INT: usize = 539;
const FN_VARIANT_AS_REAL: usize = 540;
const FN_VARIANT_AS_STRING: usize = 541;
const FN_VARIANT_AS_VECTOR3: usize = 544;
const FN_VARIANT_AS_QUAT: usize = 547;
const FN_VARIANT_DESTROY: usize = 570;
const FN_CHAR_STRING_LENGTH: usize = 571;
const FN_CHAR_STRING_GET_DATA: usize = 572;
const FN_CHAR_STRING_DESTROY: usize = 573;
const FN_STRING_NEW: usize = 574;
const FN_STRING_UTF8: usize = 678;
const FN_STRING_PARSE_UTF8: usize = 679;
const FN_STRING_DESTROY: usize = 721;
const FN_DICTIONARY_NEW: usize = 362;
const FN_DICTIONARY_DESTROY: usize = 364;
const FN_DICTIONARY_SET: usize = 375;

const FN_NS_REGISTER_CLASS: usize = 0;
const FN_NS_REGISTER_METHOD: usize = 2;

#[repr(C)]
#[derive(Clone, Copy)]
struct GdVariant {
    _opaque: [u8; 24],
}

impl GdVariant {
    const fn zeroed() -> Self {
        Self { _opaque: [0u8; 24] }
    }
}

#[repr(C)]
struct GdString {
    _opaque: [u8; 8],
}

impl GdString {
    const fn zeroed() -> Self {
        Self { _opaque: [0u8; 8] }
    }
}

#[repr(C)]
struct GdCharString {
    _opaque: [u8; 8],
}

#[repr(C)]
struct GdDictionary {
    _opaque: [u8; 8],
}

impl GdDictionary {
    const fn zeroed() -> Self {
        Self { _opaque: [0u8; 8] }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GdVector3 {
    x: f32,
    y: f32,
    z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GdQuat {
    x: f32,
    y: f32,
    z: f32,
    w: f32,
}

#[repr(C)]
struct ApiStructBase {
    type_: u32,
    version_major: u32,
    version_minor: u32,
    next: *const ApiStructBase,
}

#[repr(C)]
struct CoreHeader {
    type_: u32,
    version_major: u32,
    version_minor: u32,
    next: *const ApiStructBase,
    num_extensions: u32,
    extensions: *const *const ApiStructBase,
}

#[repr(C)]
pub struct GdnativeInitOptions {
    in_editor: u8,
    _pad0: [u8; 7],
    core_api_hash: u64,
    editor_api_hash: u64,
    no_api_hash: u64,
    report_version_mismatch: *const c_void,
    report_loading_error: *const c_void,
    gd_native_library: *mut c_void,
    api_struct: *const c_void,
    active_library_path: *const GdString,
}

type FnVariantNewNil = unsafe extern "C" fn(*mut GdVariant);
type FnVariantNewBool = unsafe extern "C" fn(*mut GdVariant, u8);
type FnVariantNewInt = unsafe extern "C" fn(*mut GdVariant, i64);
type FnVariantNewReal = unsafe extern "C" fn(*mut GdVariant, f64);
type FnVariantNewString = unsafe extern "C" fn(*mut GdVariant, *const GdString);
type FnVariantNewVector3 = unsafe extern "C" fn(*mut GdVariant, *const GdVector3);
type FnVariantNewQuat = unsafe extern "C" fn(*mut GdVariant, *const GdQuat);
type FnVariantNewDictionary = unsafe extern "C" fn(*mut GdVariant, *const GdDictionary);
type FnVariantAsBool = unsafe extern "C" fn(*const GdVariant) -> u8;
type FnVariantAsInt = unsafe extern "C" fn(*const GdVariant) -> i64;
type FnVariantAsReal = unsafe extern "C" fn(*const GdVariant) -> f64;
type FnVariantAsString = unsafe extern "C" fn(*const GdVariant) -> GdString;
type FnVariantAsVector3 = unsafe extern "C" fn(*const GdVariant) -> GdVector3;
type FnVariantAsQuat = unsafe extern "C" fn(*const GdVariant) -> GdQuat;
type FnVariantDestroy = unsafe extern "C" fn(*mut GdVariant);
type FnDictionaryNew = unsafe extern "C" fn(*mut GdDictionary);
type FnDictionaryDestroy = unsafe extern "C" fn(*mut GdDictionary);
type FnDictionarySet = unsafe extern "C" fn(*mut GdDictionary, *const GdVariant, *const GdVariant);
type FnCharStringLength = unsafe extern "C" fn(*const GdCharString) -> i32;
type FnCharStringGetData = unsafe extern "C" fn(*const GdCharString) -> *const c_char;
type FnCharStringDestroy = unsafe extern "C" fn(*mut GdCharString);
type FnStringNew = unsafe extern "C" fn(*mut GdString);
type FnStringUtf8 = unsafe extern "C" fn(*const GdString) -> GdCharString;
type FnStringParseUtf8 = unsafe extern "C" fn(*mut GdString, *const c_char) -> u8;
type FnStringDestroy = unsafe extern "C" fn(*mut GdString);

type FnNsRegisterClass = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    GdInstanceCreateFunc,
    GdInstanceDestroyFunc,
);
type FnNsRegisterMethod = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_char,
    GdMethodAttributes,
    GdInstanceMethod,
);

#[repr(C)]
struct GdInstanceCreateFunc {
    create_func: Option<unsafe extern "C" fn(*mut c_void, *mut c_void) -> *mut c_void>,
    method_data: *mut c_void,
    free_func: *mut c_void,
}

#[repr(C)]
struct GdInstanceDestroyFunc {
    destroy_func: Option<unsafe extern "C" fn(*mut c_void, *mut c_void, *mut c_void)>,
    method_data: *mut c_void,
    free_func: *mut c_void,
}

#[repr(C)]
struct GdMethodAttributes {
    rpc_type: i32,
}

#[repr(C)]
struct GdInstanceMethod {
    method: Option<
        unsafe extern "C" fn(
            *mut c_void,
            *mut c_void,
            *mut c_void,
            i32,
            *mut *mut GdVariant,
        ) -> GdVariant,
    >,
    method_data: *mut c_void,
    free_func: *mut c_void,
}

struct Api {
    core: usize,
    nativescript: usize,
}

static API: OnceLock<Api> = OnceLock::new();

fn table_fn<T: Copy>(base: usize, header: usize, index: usize) -> Option<T> {
    if base == 0 {
        return None;
    }
    unsafe {
        let slot = (base as *const u8).add(header + index * 8);
        let function = *(slot as *const *const c_void);
        if function.is_null() {
            return None;
        }
        Some(std::mem::transmute_copy::<*const c_void, T>(&function))
    }
}

fn core_fn<T: Copy>(index: usize) -> Option<T> {
    table_fn::<T>(API.get()?.core, CORE_HEADER_SIZE, index)
}

fn ns_fn<T: Copy>(index: usize) -> Option<T> {
    table_fn::<T>(API.get()?.nativescript, EXT_HEADER_SIZE, index)
}

fn make_nil() -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewNil>(FN_VARIANT_NEW_NIL) {
        unsafe { new(&mut variant) };
    }
    variant
}

fn make_bool(value: bool) -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewBool>(FN_VARIANT_NEW_BOOL) {
        unsafe { new(&mut variant, u8::from(value)) };
    }
    variant
}

fn make_int(value: i64) -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewInt>(FN_VARIANT_NEW_INT) {
        unsafe { new(&mut variant, value) };
    }
    variant
}

fn make_real(value: f64) -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewReal>(FN_VARIANT_NEW_REAL) {
        unsafe { new(&mut variant, value) };
    }
    variant
}

fn make_string(value: &str) -> GdVariant {
    unsafe {
        let mut gd_string = GdString::zeroed();
        if let Some(new) = core_fn::<FnStringNew>(FN_STRING_NEW) {
            new(&mut gd_string);
        }
        if let (Some(parse), Ok(value)) = (
            core_fn::<FnStringParseUtf8>(FN_STRING_PARSE_UTF8),
            CString::new(value),
        ) {
            parse(&mut gd_string, value.as_ptr());
        }
        let mut variant = GdVariant::zeroed();
        if let Some(new) = core_fn::<FnVariantNewString>(FN_VARIANT_NEW_STRING) {
            new(&mut variant, &gd_string);
        }
        if let Some(destroy) = core_fn::<FnStringDestroy>(FN_STRING_DESTROY) {
            destroy(&mut gd_string);
        }
        variant
    }
}

fn make_vector3(value: GdVector3) -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewVector3>(FN_VARIANT_NEW_VECTOR3) {
        unsafe { new(&mut variant, &value) };
    }
    variant
}

fn make_quat(value: GdQuat) -> GdVariant {
    let mut variant = GdVariant::zeroed();
    if let Some(new) = core_fn::<FnVariantNewQuat>(FN_VARIANT_NEW_QUAT) {
        unsafe { new(&mut variant, &value) };
    }
    variant
}

fn destroy_variant(variant: &mut GdVariant) {
    if let Some(destroy) = core_fn::<FnVariantDestroy>(FN_VARIANT_DESTROY) {
        unsafe { destroy(variant) };
    }
}

fn sign(value: bool) -> f32 {
    if value {
        1.0
    } else {
        -1.0
    }
}

fn read_bool(variant: *const GdVariant) -> bool {
    core_fn::<FnVariantAsBool>(FN_VARIANT_AS_BOOL)
        .map(|f| unsafe { f(variant) } != 0)
        .unwrap_or(false)
}

fn read_int(variant: *const GdVariant) -> i64 {
    core_fn::<FnVariantAsInt>(FN_VARIANT_AS_INT)
        .map(|f| unsafe { f(variant) })
        .unwrap_or(0)
}

fn read_real(variant: *const GdVariant) -> f64 {
    core_fn::<FnVariantAsReal>(FN_VARIANT_AS_REAL)
        .map(|f| unsafe { f(variant) })
        .unwrap_or(0.0)
}

fn read_vector3(variant: *const GdVariant) -> GdVector3 {
    core_fn::<FnVariantAsVector3>(FN_VARIANT_AS_VECTOR3)
        .map(|f| unsafe { f(variant) })
        .unwrap_or_default()
}

fn read_quat(variant: *const GdVariant) -> GdQuat {
    core_fn::<FnVariantAsQuat>(FN_VARIANT_AS_QUAT)
        .map(|f| unsafe { f(variant) })
        .unwrap_or_default()
}

fn read_string(variant: *const GdVariant) -> String {
    unsafe {
        let Some(as_string) = core_fn::<FnVariantAsString>(FN_VARIANT_AS_STRING) else {
            return String::new();
        };
        let mut gd_string = as_string(variant);

        let mut char_string = core_fn::<FnStringUtf8>(FN_STRING_UTF8).map(|f| f(&gd_string));
        let result = match char_string {
            Some(ref mut cs) => {
                let length = core_fn::<FnCharStringLength>(FN_CHAR_STRING_LENGTH)
                    .map(|f| f(cs))
                    .unwrap_or(0);
                let data = core_fn::<FnCharStringGetData>(FN_CHAR_STRING_GET_DATA)
                    .map(|f| f(cs))
                    .unwrap_or(std::ptr::null());
                if data.is_null() || length <= 0 {
                    String::new()
                } else {
                    let bytes = std::slice::from_raw_parts(data as *const u8, length as usize);
                    String::from_utf8_lossy(bytes).into_owned()
                }
            }
            None => String::new(),
        };

        if let Some(destroy) = core_fn::<FnCharStringDestroy>(FN_CHAR_STRING_DESTROY) {
            if let Some(ref mut cs) = char_string {
                destroy(cs);
            }
        }
        if let Some(destroy) = core_fn::<FnStringDestroy>(FN_STRING_DESTROY) {
            destroy(&mut gd_string);
        }

        result
    }
}

fn write_event(ret: *mut GdVariant, event: Option<&Event>) {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            *ret = make_nil();
            return;
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        if let Some(event) = event {
            let signs = event.scale_signs;
            let entries = [
                ("kind", make_int(i64::from(event.kind))),
                ("player_id", make_int(i64::from(event.player_id))),
                ("scene", make_int(i64::from(event.scene))),
                ("origin", make_int(i64::from(event.origin))),
                ("pet_count", make_int(i64::from(event.pet_count))),
                (
                    "scale_signs",
                    make_vector3(GdVector3 {
                        x: sign(signs.x),
                        y: sign(signs.y),
                        z: sign(signs.z),
                    }),
                ),
                (
                    "position",
                    make_vector3(GdVector3 {
                        x: event.position.x,
                        y: event.position.y,
                        z: event.position.z,
                    }),
                ),
                (
                    "rotation",
                    make_quat(GdQuat {
                        x: event.rotation.x,
                        y: event.rotation.y,
                        z: event.rotation.z,
                        w: event.rotation.w,
                    }),
                ),
                ("collectible_id", make_int(i64::from(event.collectible_id))),
                ("request_id", make_int(i64::from(event.request_id))),
            ];

            for (key, mut value) in entries {
                let mut key_variant = make_string(key);
                dictionary_set(&mut dictionary, &key_variant, &value);
                destroy_variant(&mut key_variant);
                destroy_variant(&mut value);
            }
        }

        variant_new_dictionary(ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
    }
}

fn make_shape_box(shape_box: &everyone_library::shapes::ShapeBox) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        let entries = [
            (
                "position",
                make_vector3(GdVector3 {
                    x: shape_box.position[0],
                    y: shape_box.position[1],
                    z: shape_box.position[2],
                }),
            ),
            (
                "rotation",
                make_quat(GdQuat {
                    x: shape_box.rotation[0],
                    y: shape_box.rotation[1],
                    z: shape_box.rotation[2],
                    w: shape_box.rotation[3],
                }),
            ),
            (
                "scale",
                make_vector3(GdVector3 {
                    x: shape_box.scale[0],
                    y: shape_box.scale[1],
                    z: shape_box.scale[2],
                }),
            ),
            ("mesh", make_int(i64::from(shape_box.mesh))),
            ("material", make_int(i64::from(shape_box.material))),
        ];

        for (key, mut value) in entries {
            let mut key_variant = make_string(key);
            dictionary_set(&mut dictionary, &key_variant, &value);
            destroy_variant(&mut key_variant);
            destroy_variant(&mut value);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

fn make_pets(pets: &[PetRender]) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        for (index, pet) in pets.iter().enumerate() {
            let mut entry = GdDictionary::zeroed();
            dictionary_new(&mut entry);
            let entries = [
                (
                    "position",
                    make_vector3(GdVector3 {
                        x: pet.position[0],
                        y: pet.position[1],
                        z: pet.position[2],
                    }),
                ),
                (
                    "rotation",
                    make_quat(GdQuat {
                        x: pet.rotation[0],
                        y: pet.rotation[1],
                        z: pet.rotation[2],
                        w: pet.rotation[3],
                    }),
                ),
            ];
            for (key, mut value) in entries {
                let mut key_variant = make_string(key);
                dictionary_set(&mut entry, &key_variant, &value);
                destroy_variant(&mut key_variant);
                destroy_variant(&mut value);
            }

            let mut entry_variant = GdVariant::zeroed();
            variant_new_dictionary(&mut entry_variant, &entry);
            if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY)
            {
                dictionary_destroy(&mut entry);
            }

            let mut key = make_int(index as i64);
            dictionary_set(&mut dictionary, &key, &entry_variant);
            destroy_variant(&mut key);
            destroy_variant(&mut entry_variant);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

fn make_render_player(player: &everyone_library::render::FramePlayer) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        let entries = [
            (
                "position",
                make_vector3(GdVector3 {
                    x: player.position[0],
                    y: player.position[1],
                    z: player.position[2],
                }),
            ),
            (
                "rotation",
                make_quat(GdQuat {
                    x: player.rotation[0],
                    y: player.rotation[1],
                    z: player.rotation[2],
                    w: player.rotation[3],
                }),
            ),
            ("pet_count", make_int(player.pets.len() as i64)),
            ("pets", make_pets(&player.pets)),
        ];

        for (key, mut value) in entries {
            let mut key_variant = make_string(key);
            dictionary_set(&mut dictionary, &key_variant, &value);
            destroy_variant(&mut key_variant);
            destroy_variant(&mut value);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

fn make_render_collectible(collectible: &everyone_library::render::FrameCollectible) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        let entries = [
            (
                "position",
                make_vector3(GdVector3 {
                    x: collectible.position[0],
                    y: collectible.position[1],
                    z: collectible.position[2],
                }),
            ),
            ("origin", make_int(i64::from(collectible.origin))),
        ];

        for (key, mut value) in entries {
            let mut key_variant = make_string(key);
            dictionary_set(&mut dictionary, &key_variant, &value);
            destroy_variant(&mut key_variant);
            destroy_variant(&mut value);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

fn make_search_query(component: &str, tag: &str, object_name: &str, child_path: &str) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        let entries = [
            ("component", make_string(component)),
            ("tag", make_string(tag)),
            ("object_name", make_string(object_name)),
            ("child_path", make_string(child_path)),
        ];

        for (key, mut value) in entries {
            let mut key_variant = make_string(key);
            dictionary_set(&mut dictionary, &key_variant, &value);
            destroy_variant(&mut key_variant);
            destroy_variant(&mut value);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

fn make_render_frame(frame: &everyone_library::render::Frame) -> GdVariant {
    unsafe {
        let (Some(dictionary_new), Some(dictionary_set), Some(variant_new_dictionary)) = (
            core_fn::<FnDictionaryNew>(FN_DICTIONARY_NEW),
            core_fn::<FnDictionarySet>(FN_DICTIONARY_SET),
            core_fn::<FnVariantNewDictionary>(FN_VARIANT_NEW_DICTIONARY),
        ) else {
            return make_nil();
        };

        let mut players = GdDictionary::zeroed();
        dictionary_new(&mut players);
        for player in &frame.players {
            let mut key = make_int(i64::from(player.id));
            let mut value = make_render_player(player);
            dictionary_set(&mut players, &key, &value);
            destroy_variant(&mut key);
            destroy_variant(&mut value);
        }
        let mut players_variant = GdVariant::zeroed();
        variant_new_dictionary(&mut players_variant, &players);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut players);
        }

        let mut collectibles = GdDictionary::zeroed();
        dictionary_new(&mut collectibles);
        for collectible in &frame.collectibles {
            let mut key = make_int(i64::from(collectible.id));
            let mut value = make_render_collectible(collectible);
            dictionary_set(&mut collectibles, &key, &value);
            destroy_variant(&mut key);
            destroy_variant(&mut value);
        }
        let mut collectibles_variant = GdVariant::zeroed();
        variant_new_dictionary(&mut collectibles_variant, &collectibles);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut collectibles);
        }

        let mut dictionary = GdDictionary::zeroed();
        dictionary_new(&mut dictionary);

        let mut players_key = make_string("players");
        dictionary_set(&mut dictionary, &players_key, &players_variant);
        destroy_variant(&mut players_key);
        destroy_variant(&mut players_variant);

        let mut collectibles_key = make_string("collectibles");
        dictionary_set(&mut dictionary, &collectibles_key, &collectibles_variant);
        destroy_variant(&mut collectibles_key);
        destroy_variant(&mut collectibles_variant);

        let entries = [
            ("local_pet_count", make_int(frame.local_pets.len() as i64)),
            ("local_pets", make_pets(&frame.local_pets)),
        ];

        for (key, mut value) in entries {
            let mut key_variant = make_string(key);
            dictionary_set(&mut dictionary, &key_variant, &value);
            destroy_variant(&mut key_variant);
            destroy_variant(&mut value);
        }

        let mut ret = GdVariant::zeroed();
        variant_new_dictionary(&mut ret, &dictionary);
        if let Some(dictionary_destroy) = core_fn::<FnDictionaryDestroy>(FN_DICTIONARY_DESTROY) {
            dictionary_destroy(&mut dictionary);
        }
        ret
    }
}

#[derive(Default)]
struct Instance {
    client: Option<Arc<Client>>,
}

const METHOD_START: usize = 0;
const METHOD_STOP: usize = 1;
const METHOD_SET_ENGINE_SPACE: usize = 2;
const METHOD_SET_PLAYER_POSE: usize = 3;
const METHOD_SET_LOCAL_SCENE: usize = 4;
const METHOD_SET_CAMERA_POSE: usize = 5;
const METHOD_POLL_EVENT: usize = 6;
const METHOD_SHAPE_BOX_COUNT: usize = 7;
const METHOD_SHAPE_BOX: usize = 8;
const METHOD_RENDER_FRAME: usize = 9;
const METHOD_UNITS_PER_METER: usize = 10;
const METHOD_ORIGIN_ID: usize = 11;
const METHOD_SET_ORIGIN_TRANSFORM: usize = 12;
const METHOD_CLEAR_ORIGINS: usize = 13;
const METHOD_OBJECT_SEARCH_COUNT: usize = 14;
const METHOD_OBJECT_SEARCH_QUERY: usize = 15;
const METHOD_SUBMIT_SCENE_DUMP: usize = 16;
const METHOD_INSPECTION_QUERY_COUNT: usize = 17;
const METHOD_INSPECTION_QUERY: usize = 18;
const METHOD_SUBMIT_INSPECTION_RESULT: usize = 19;
const METHOD_INSPECTION_OFFSET: usize = 20;
const METHOD_INSPECTION_LIMIT: usize = 21;
const METHOD_SET_CAMERA_MODE: usize = 22;

const METHODS: [&str; 23] = [
    "start",
    "stop",
    "set_engine_space",
    "set_player_pose",
    "set_local_scene",
    "set_camera_pose",
    "poll_event",
    "shape_box_count",
    "shape_box",
    "render_frame",
    "units_per_meter",
    "origin_id",
    "set_origin_transform",
    "clear_origins",
    "object_search_count",
    "object_search_query",
    "submit_scene_dump",
    "inspection_query_count",
    "inspection_query",
    "submit_inspection_result",
    "inspection_offset",
    "inspection_limit",
    "set_camera_mode",
];

extern "C" fn create_instance(_instance: *mut c_void, _method_data: *mut c_void) -> *mut c_void {
    Box::into_raw(Box::new(Instance::default())) as *mut c_void
}

unsafe extern "C" fn destroy_instance(
    _instance: *mut c_void,
    _method_data: *mut c_void,
    user_data: *mut c_void,
) {
    unsafe {
        if !user_data.is_null() {
            drop(Box::from_raw(user_data as *mut Instance));
        }
    }
}

unsafe extern "C" fn method_invoke(
    _instance: *mut c_void,
    method_data: *mut c_void,
    user_data: *mut c_void,
    argument_count: i32,
    args: *mut *mut GdVariant,
) -> GdVariant {
    unsafe {
        let mut ret = make_nil();

        if user_data.is_null() || args.is_null() {
            return ret;
        }
        let instance = &mut *(user_data as *mut Instance);
        let count = argument_count.max(0) as usize;

        let arg = |index: usize| -> *const GdVariant {
            if index < count {
                *args.add(index)
            } else {
                std::ptr::null()
            }
        };

        match method_data as usize {
            METHOD_START => {
                if instance.client.is_none() && count >= 2 {
                    let rai_pal_host = read_string(arg(0));
                    let log_path = read_string(arg(1));
                    instance.client = Some(everyone_library::start_client(
                        Some(rai_pal_host.as_str()),
                        Some(log_path.as_str()),
                    ));
                }
            }
            METHOD_STOP => {
                if let Some(client) = instance.client.take() {
                    client.shutdown();
                }
            }
            METHOD_SET_ENGINE_SPACE => {
                if let Some(client) = &instance.client {
                    let right = read_vector3(arg(1));
                    let forward = read_vector3(arg(2));
                    let up = read_vector3(arg(3));
                    client.local.set_engine_space(
                        read_real(arg(0)) as f32,
                        [right.x, right.y, right.z],
                        [forward.x, forward.y, forward.z],
                        [up.x, up.y, up.z],
                    );
                }
            }
            METHOD_SET_PLAYER_POSE => {
                if let Some(client) = &instance.client {
                    let position = read_vector3(arg(0));
                    let rotation = read_quat(arg(1));
                    client.local.set_player_pose(
                        everyone_library::ProtocolVector3 {
                            x: position.x,
                            y: position.y,
                            z: position.z,
                        },
                        everyone_library::ProtocolQuaternion {
                            x: rotation.x,
                            y: rotation.y,
                            z: rotation.z,
                            w: rotation.w,
                        },
                    );
                }
            }
            METHOD_SET_LOCAL_SCENE => {
                if let Some(client) = &instance.client {
                    client.set_local_scene(
                        read_int(arg(0)) as i32,
                        read_int(arg(1)) as i32,
                        everyone_library::ProtocolBool3 {
                            x: read_bool(arg(2)),
                            y: read_bool(arg(3)),
                            z: read_bool(arg(4)),
                        },
                    );
                }
            }
            METHOD_SET_CAMERA_POSE => {
                if let Some(client) = &instance.client {
                    let position = read_vector3(arg(0));
                    let rotation = read_quat(arg(1));
                    client.local.set_camera_pose(
                        everyone_library::ProtocolVector3 {
                            x: position.x,
                            y: position.y,
                            z: position.z,
                        },
                        everyone_library::ProtocolQuaternion {
                            x: rotation.x,
                            y: rotation.y,
                            z: rotation.z,
                            w: rotation.w,
                        },
                        read_real(arg(2)) as f32,
                        read_real(arg(3)) as f32,
                        read_real(arg(4)) as f32,
                    );
                }
            }
            METHOD_POLL_EVENT => {
                let event = instance
                    .client
                    .as_ref()
                    .and_then(|client| client.poll_event());
                write_event(&mut ret, event.as_ref());
            }
            METHOD_SHAPE_BOX_COUNT => {
                let shape = read_int(arg(0)) as i32;
                ret = make_int(i64::from(
                    everyone_library::shapes::boxes(shape).len() as i32
                ));
            }
            METHOD_SHAPE_BOX => {
                let shape = read_int(arg(0)) as i32;
                let index = read_int(arg(1)).max(0) as usize;
                if let Some(shape_box) = everyone_library::shapes::boxes(shape).get(index) {
                    ret = make_shape_box(shape_box);
                }
            }
            METHOD_RENDER_FRAME => {
                if let Some(client) = &instance.client {
                    let frame = everyone_library::render::frame(client);
                    ret = make_render_frame(&frame);
                }
            }
            METHOD_SUBMIT_SCENE_DUMP => {
                if let Some(client) = &instance.client {
                    client.submit_scene_dump(&read_string(arg(0)), read_bool(arg(1)));
                }
            }
            METHOD_INSPECTION_QUERY_COUNT => {
                ret = make_int(i64::from(everyone_library::inspection_query_count(
                    read_int(arg(0)) as i32,
                    read_bool(arg(1)),
                )));
            }
            METHOD_INSPECTION_QUERY => {
                if let Some((component, tag, object_name, child_path)) =
                    everyone_library::inspection_query(
                        read_int(arg(0)) as i32,
                        read_bool(arg(1)),
                        read_int(arg(2)) as i32,
                    )
                {
                    ret = make_search_query(&component, &tag, &object_name, &child_path);
                }
            }
            METHOD_SUBMIT_INSPECTION_RESULT => {
                everyone_library::submit_inspection_result(
                    read_int(arg(0)) as i32,
                    &read_string(arg(1)),
                );
            }
            METHOD_INSPECTION_OFFSET => {
                ret = make_int(i64::from(everyone_library::inspection_offset(
                    read_int(arg(0)) as i32,
                )));
            }
            METHOD_INSPECTION_LIMIT => {
                ret = make_int(i64::from(everyone_library::inspection_limit(
                    read_int(arg(0)) as i32,
                )));
            }
            METHOD_SET_CAMERA_MODE => {
                everyone_library::set_camera_mode(Some(read_bool(arg(0))));
            }
            METHOD_UNITS_PER_METER => {
                if let Some(client) = &instance.client {
                    ret = make_real(f64::from(client.local.units_per_meter()));
                }
            }
            METHOD_ORIGIN_ID => {
                ret = make_int(i64::from(everyone_library::origin_id(&read_string(arg(0)))));
            }
            METHOD_SET_ORIGIN_TRANSFORM => {
                if let Some(client) = &instance.client {
                    let position = read_vector3(arg(1));
                    let rotation = read_quat(arg(2));
                    let inv = 1.0 / client.local.units_per_meter();
                    client.set_origin_transform(
                        read_int(arg(0)) as i32,
                        everyone_library::ProtocolVector3 {
                            x: position.x * inv,
                            y: position.y * inv,
                            z: position.z * inv,
                        },
                        everyone_library::ProtocolQuaternion {
                            x: rotation.x,
                            y: rotation.y,
                            z: rotation.z,
                            w: rotation.w,
                        },
                    );
                }
            }
            METHOD_CLEAR_ORIGINS => {
                if let Some(client) = &instance.client {
                    client.clear_origins();
                }
            }
            METHOD_OBJECT_SEARCH_COUNT => {
                if let Some(client) = &instance.client {
                    let settings = client.settings();
                    let search = match read_int(arg(0)) {
                        0 => &settings.local_player,
                        1 => &settings.main_camera,
                        2 => &settings.origin,
                        _ => return ret,
                    };
                    let queries = if read_bool(arg(1)) {
                        &search.include
                    } else {
                        &search.exclude
                    };
                    ret = make_int(queries.len() as i64);
                }
            }
            METHOD_OBJECT_SEARCH_QUERY => {
                if let Some(client) = &instance.client {
                    let settings = client.settings();
                    let search = match read_int(arg(0)) {
                        0 => &settings.local_player,
                        1 => &settings.main_camera,
                        2 => &settings.origin,
                        _ => return ret,
                    };
                    let queries = if read_bool(arg(1)) {
                        &search.include
                    } else {
                        &search.exclude
                    };
                    let index = read_int(arg(2)).max(0) as usize;
                    if let Some(query) = queries.get(index) {
                        ret = make_search_query(
                            &query.component,
                            &query.tag,
                            &query.object_name,
                            &query.child_path,
                        );
                    }
                }
            }
            _ => {}
        }

        ret
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn godot_gdnative_init(options: *mut GdnativeInitOptions) {
    unsafe {
        if options.is_null() {
            return;
        }
        let core = (*options).api_struct as *const CoreHeader;
        if core.is_null() {
            return;
        }

        let mut nativescript: *const ApiStructBase = std::ptr::null();
        let count = (*core).num_extensions as usize;
        let extensions = (*core).extensions;
        if !extensions.is_null() {
            for index in 0..count {
                let extension = *extensions.add(index);
                if !extension.is_null() && (*extension).type_ == EXT_TYPE_NATIVESCRIPT {
                    nativescript = extension;
                    break;
                }
            }
        }

        let _ = API.set(Api {
            core: core as usize,
            nativescript: nativescript as usize,
        });
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn godot_gdnative_terminate(_options: *mut c_void) {}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn godot_nativescript_init(handle: *mut c_void) {
    unsafe {
        let (Some(register_class), Some(register_method)) = (
            ns_fn::<FnNsRegisterClass>(FN_NS_REGISTER_CLASS),
            ns_fn::<FnNsRegisterMethod>(FN_NS_REGISTER_METHOD),
        ) else {
            return;
        };

        let Ok(class_name) = CString::new("EveryoneClient") else {
            return;
        };
        let Ok(base_name) = CString::new("Reference") else {
            return;
        };

        register_class(
            handle,
            class_name.as_ptr(),
            base_name.as_ptr(),
            GdInstanceCreateFunc {
                create_func: Some(create_instance),
                method_data: std::ptr::null_mut(),
                free_func: std::ptr::null_mut(),
            },
            GdInstanceDestroyFunc {
                destroy_func: Some(destroy_instance),
                method_data: std::ptr::null_mut(),
                free_func: std::ptr::null_mut(),
            },
        );

        for (id, name) in METHODS.iter().enumerate() {
            let Ok(method_name) = CString::new(*name) else {
                continue;
            };
            register_method(
                handle,
                class_name.as_ptr(),
                method_name.as_ptr(),
                GdMethodAttributes { rpc_type: 0 },
                GdInstanceMethod {
                    method: Some(method_invoke),
                    method_data: id as *mut c_void,
                    free_func: std::ptr::null_mut(),
                },
            );
        }
    }
}
