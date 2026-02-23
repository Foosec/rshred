use crate::components::{DiskList, ErasurePanel, PastTasks, ProfileForm, ProfileList};
use leptos::prelude::*;
use leptos::task::spawn_local;
use shared_types::{Disk, ErasureAlgorithm, ErasureProfile, ErasureStep, ErasureTask};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> JsValue;
}

// Load disks from backend
fn load_disks(set_disks: WriteSignal<Vec<Disk>>) {
    spawn_local(async move {
        let result = invoke("disks", JsValue::NULL).await;
        match serde_wasm_bindgen::from_value::<Vec<Disk>>(result) {
            Ok(disk_list) => {
                set_disks.set(disk_list);
            }
            Err(e) => {
                leptos::logging::log!("Error loading disks: {}", e);
            }
        }
    });
}

// Load profiles from backend
fn load_profiles(set_profiles: WriteSignal<Vec<ErasureProfile>>) {
    spawn_local(async move {
        let result = invoke("get_profiles", JsValue::NULL).await;
        match serde_wasm_bindgen::from_value::<Vec<ErasureProfile>>(result) {
            Ok(profile_list) => {
                set_profiles.set(profile_list);
            }
            Err(e) => {
                leptos::logging::log!("Error loading profiles: {}", e);
            }
        }
    });
}

#[component]
pub fn App() -> impl IntoView {
    // State for disks
    let (disks, set_disks) = signal(vec![]);
    let (selected_disks, set_selected_disks) = signal::<Vec<Disk>>(vec![]);

    // State for profiles
    let (profiles, set_profiles) = signal(vec![]);
    let (selected_profile, set_selected_profile) = signal::<Option<ErasureProfile>>(None);

    // State for profile creation/editing
    let (show_profile_form, set_show_profile_form) = signal(false);
    let (editing_profile, set_editing_profile) = signal::<Option<ErasureProfile>>(None);
    let (profile_name, set_profile_name) = signal(String::new());
    let (profile_description, set_profile_description) = signal(String::new());
    let (profile_steps, set_profile_steps) = signal(vec![ErasureStep {
        passes: 1,
        algorithm: ErasureAlgorithm::ZeroFill,
    }]);

    // Callbacks for refreshing data
    let refresh_disks = Callback::new(move |_| load_disks(set_disks));
    let refresh_profiles = Callback::new(move |_| load_profiles(set_profiles));

    // State for erasure tasks
    let (erasure_tasks, set_erasure_tasks) = signal::<Vec<ErasureTask>>(vec![]);
    let (past_tasks_refresh_nonce, set_past_tasks_refresh_nonce) = signal::<u64>(0);
    let (active_tasks_panel, set_active_tasks_panel) = signal(true);
    let refresh_past_tasks = Callback::new(move |_| {
        set_past_tasks_refresh_nonce.update(|n| *n += 1);
    });

    // Load initial data
    spawn_local(async move {
        load_disks(set_disks);
        load_profiles(set_profiles);
    });

    view! {
        <main class="container">
            <h1>"Rusty Shredder"</h1>

            <div class="tasks-panel-tabs">
                <button
                    class="tasks-tab-btn"
                    class:active=move || active_tasks_panel.get()
                    on:click=move |_| set_active_tasks_panel.set(true)
                >
                    "Active Erasures"
                </button>
                <button
                    class="tasks-tab-btn"
                    class:active=move || !active_tasks_panel.get()
                    on:click=move |_| set_active_tasks_panel.set(false)
                >
                    "Past Tasks"
                </button>
            </div>

            <div style:display=move || if active_tasks_panel.get() { "block" } else { "none" }>
                <DiskList
                    disks=disks
                    selected_disks=selected_disks
                    set_selected_disks=set_selected_disks
                    refresh_disks=refresh_disks
                    erasure_tasks=erasure_tasks
                />

                <ProfileList
                    profiles=profiles
                    selected_profile=selected_profile
                    set_selected_profile=set_selected_profile
                    set_show_profile_form=set_show_profile_form
                    set_editing_profile=set_editing_profile
                    set_profile_name=set_profile_name
                    set_profile_description=set_profile_description
                    set_profile_steps=set_profile_steps
                    refresh_profiles=refresh_profiles
                />

                <div class="section">
                    <ErasurePanel
                        _disks=disks
                        selected_disks=selected_disks
                        set_selected_disks=set_selected_disks
                        selected_profile=selected_profile
                        erasure_tasks=erasure_tasks
                        set_erasure_tasks=set_erasure_tasks
                        refresh_past_tasks=refresh_past_tasks
                    />
                </div>

                <ProfileForm
                    show=show_profile_form
                    set_show=set_show_profile_form
                    profile_name=profile_name
                    set_profile_name=set_profile_name
                    profile_description=profile_description
                    set_profile_description=set_profile_description
                    profile_steps=profile_steps
                    set_profile_steps=set_profile_steps
                    editing_profile=editing_profile
                    set_editing_profile=set_editing_profile
                    refresh_profiles=refresh_profiles
                />
            </div>

            <div style:display=move || if active_tasks_panel.get() { "none" } else { "block" }>
                <PastTasks refresh_nonce=past_tasks_refresh_nonce />
            </div>
        </main>
    }
}
