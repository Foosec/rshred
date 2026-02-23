use leptos::prelude::*;
use leptos::task::spawn_local;
use serde_json::json;
use shared_types::{ErasureProfile, ErasureStep};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> JsValue;
}

#[component]
pub fn ProfileList(
    profiles: ReadSignal<Vec<ErasureProfile>>,
    selected_profile: ReadSignal<Option<ErasureProfile>>,
    set_selected_profile: WriteSignal<Option<ErasureProfile>>,
    set_show_profile_form: WriteSignal<bool>,
    set_editing_profile: WriteSignal<Option<ErasureProfile>>,
    set_profile_name: WriteSignal<String>,
    set_profile_description: WriteSignal<String>,
    set_profile_steps: WriteSignal<Vec<ErasureStep>>,
    refresh_profiles: Callback<()>,
) -> impl IntoView {
    // Select profile
    let select_profile = move |profile: ErasureProfile| set_selected_profile.set(Some(profile));

    // Delete profile
    let delete_profile = move |profile: ErasureProfile| {
        let profile_name = profile.name.clone();
        let profile_check = profile.clone();

        spawn_local(async move {
            let command_args = json!({ "name": profile_name });
            let args = serde_wasm_bindgen::to_value(&command_args).unwrap();
            let _ = invoke("delete_profile", args).await;

            set_selected_profile.update(|sel| {
                if sel.as_ref() == Some(&profile_check) {
                    *sel = None;
                }
            });

            refresh_profiles.run(());
        });
    };

    // Edit profile
    let edit_profile = move |profile: ErasureProfile| {
        set_profile_name.set(profile.name.clone());
        set_profile_description.set(profile.description.clone());
        set_profile_steps.set(profile.steps.clone());
        set_editing_profile.set(Some(profile));
        set_show_profile_form.set(true);
    };

    view! {
        <div class="section">
            <h2>"Erasure Profiles"</h2>
            <button on:click=move |_| set_show_profile_form.set(true)>"Create New Profile"</button>

            <table class="profile-table">
                <thead>
                    <tr>
                        <th>"Select"</th>
                        <th>"Name"</th>
                        <th>"Description"</th>
                        <th>"Steps"</th>
                        <th>"Actions"</th>
                    </tr>
                </thead>
                <tbody>
                    {move || profiles.get().iter().cloned().map(|profile_row| {
                        let is_selected = selected_profile.with(|sel| sel.as_ref() == Some(&profile_row));
                        let select_target = profile_row.clone();
                        let edit_target = profile_row.clone();
                        let delete_target = profile_row.clone();
                        let name = profile_row.name.clone();
                        let description = profile_row.description.clone();
                        let steps_len = profile_row.steps.len();

                        view! {
                            <tr class:selected=is_selected>
                                <td>
                                    <input
                                        type="radio"
                                        name="selected_profile"
                                        checked=is_selected
                                        on:change=move |_| select_profile(select_target.clone())
                                    />
                                </td>
                                <td>{name}</td>
                                <td>{description}</td>
                                <td>{steps_len}</td>
                                <td>
                                    <button on:click=move |_| edit_profile(edit_target.clone())>"Edit"</button>
                                    <button on:click=move |_| delete_profile(delete_target.clone())>"Delete"</button>
                                </td>
                            </tr>
                        }
                    }).collect::<Vec<_>>()}
                </tbody>
            </table>
        </div>
    }
}
