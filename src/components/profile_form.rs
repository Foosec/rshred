use leptos::prelude::*;
use leptos::{ev::SubmitEvent, task::spawn_local};
use serde_json::json;
use shared_types::{ErasureAlgorithm, ErasureProfile, ErasureStep};
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlInputElement, HtmlSelectElement, HtmlTextAreaElement};

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "__TAURI__", "core"])]
    async fn invoke(cmd: &str, args: JsValue) -> JsValue;
}

#[component]
pub fn ProfileForm(
    show: ReadSignal<bool>,
    set_show: WriteSignal<bool>,
    profile_name: ReadSignal<String>,
    set_profile_name: WriteSignal<String>,
    profile_description: ReadSignal<String>,
    set_profile_description: WriteSignal<String>,
    profile_steps: ReadSignal<Vec<ErasureStep>>,
    set_profile_steps: WriteSignal<Vec<ErasureStep>>,
    editing_profile: ReadSignal<Option<ErasureProfile>>,
    set_editing_profile: WriteSignal<Option<ErasureProfile>>,
    refresh_profiles: Callback<()>,
) -> impl IntoView {
    let reset_form = move || {
        set_profile_name.set(String::new());
        set_profile_description.set(String::new());
        set_profile_steps.set(vec![ErasureStep {
            passes: 1,
            algorithm: ErasureAlgorithm::ZeroFill,
        }]);
        set_editing_profile.set(None);
        set_show.set(false);
    };

    // Save profile
    let save_profile = move |ev: SubmitEvent| {
        ev.prevent_default();

        let profile = ErasureProfile {
            name: profile_name.get(),
            description: profile_description.get(),
            steps: profile_steps.get(),
        };

        spawn_local(async move {
            let args = serde_wasm_bindgen::to_value(&json!({ "profile": profile }))
                .expect("failed to serialize profile");
            let cmd = if editing_profile.get().is_some() {
                "update_profile"
            } else {
                "create_profile"
            };
            let _ = invoke(cmd, args).await;

            reset_form();
            refresh_profiles.run(());
        });
    };

    // Cancel form
    let cancel_form = move |_| reset_form();

    // Add new step
    let add_step = move |_| {
        set_profile_steps.update(|steps| {
            steps.push(ErasureStep {
                passes: 1,
                algorithm: ErasureAlgorithm::ZeroFill,
            });
        });
    };

    // Remove step
    let remove_step = move |index: usize| {
        set_profile_steps.update(|steps| {
            if steps.len() > 1 {
                steps.remove(index);
            }
        });
    };

    // Update step passes
    let update_step_passes = move |index: usize, passes: u32| {
        set_profile_steps.update(|steps| {
            if let Some(step) = steps.get_mut(index) {
                step.passes = passes;
            }
        });
    };

    // Update step algorithm
    let update_step_algorithm = move |index: usize, algorithm: ErasureAlgorithm| {
        set_profile_steps.update(|steps| {
            if let Some(step) = steps.get_mut(index) {
                step.algorithm = algorithm;
            }
        });
    };

    view! {
        <Show
            when=move || show.get()
            fallback=|| view! { <div></div> }
        >
            <div class="profile-form-overlay">
                <div class="profile-form">
                    <h3>
                        {move || if editing_profile.get().is_some() {
                            "Edit Profile"
                        } else {
                            "Create New Profile"
                        }}
                    </h3>

                    <form on:submit=save_profile>
                        <div class="form-group">
                            <label for="profile-name">"Profile Name:"</label>
                            <input
                                type="text"
                                id="profile-name"
                                prop:value=move || profile_name.get()
                                on:input=move |ev| {
                                    if let Some(input) = ev
                                        .target()
                                        .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                                    {
                                        set_profile_name.set(input.value());
                                    }
                                }
                                required
                            />
                        </div>

                        <div class="form-group">
                            <label for="profile-description">"Description:"</label>
                            <textarea
                                id="profile-description"
                                prop:value=move || profile_description.get()
                                on:input=move |ev| {
                                    if let Some(textarea) = ev
                                        .target()
                                        .and_then(|t| t.dyn_into::<HtmlTextAreaElement>().ok())
                                    {
                                        set_profile_description.set(textarea.value());
                                    }
                                }
                            ></textarea>
                        </div>

                        <div class="form-group">
                            <label>"Erasure Steps:"</label>
                            <div class="steps-container">
                                {move || {
                                    profile_steps.get().into_iter().enumerate().map(|(index, step)| {
                                        let remove_step_clone = remove_step;
                                        let update_passes_clone = update_step_passes;
                                        let update_algorithm_clone = update_step_algorithm;

                                        // Clone the algorithm for use in the select options
                                        let algorithm = step.algorithm.clone();

                                        view! {
                                            <div class="step-item">
                                                <div class="step-header">
                                                    <h4>{format!("Step {}", index + 1)}</h4>
                                                    <button
                                                        type="button"
                                                        class="remove-step-btn"
                                                        disabled=move || profile_steps.get().len() <= 1
                                                        on:click=move |_| remove_step_clone(index)
                                                    >
                                                        "Remove"
                                                    </button>
                                                </div>

                                                <div class="step-fields">
                                                    <div class="field">
                                                        <label>"Passes:"</label>
                                                        <input
                                                            type="number"
                                                            min="1"
                                                            max="100"
                                                            prop:value=step.passes
                                                            on:input=move |ev| {
                                                                if let Some(input) = ev
                                                                    .target()
                                                                    .and_then(|t| t.dyn_into::<HtmlInputElement>().ok())
                                                                {
                                                                    if let Ok(passes) = input.value().parse::<u32>() {
                                                                        update_passes_clone(index, passes);
                                                                    }
                                                                }
                                                            }
                                                        />
                                                    </div>

                                                    <div class="field">
                                                        <label>"Algorithm:"</label>
                                                        <select
                                                            on:change=move |ev| {
                                                                if let Some(select) = ev
                                                                    .target()
                                                                    .and_then(|t| t.dyn_into::<HtmlSelectElement>().ok())
                                                                {
                                                                    let algorithm = match select.value().as_str() {
                                                                        "RandomFill" => ErasureAlgorithm::RandomFill,
                                                                        _ => ErasureAlgorithm::ZeroFill,
                                                                    };
                                                                    update_algorithm_clone(index, algorithm);
                                                                }
                                                            }
                                                        >
                                                            <option
                                                                value="ZeroFill"
                                                                selected=matches!(algorithm, ErasureAlgorithm::ZeroFill)
                                                            >
                                                                "Zero Fill"
                                                            </option>
                                                            <option
                                                                value="RandomFill"
                                                                selected=matches!(algorithm, ErasureAlgorithm::RandomFill)
                                                            >
                                                                "Random Fill"
                                                            </option>
                                                        </select>
                                                    </div>
                                                </div>
                                            </div>
                                        }
                                    }).collect::<Vec<_>>()
                                }}

                                <button type="button" class="add-step-btn" on:click=add_step>
                                    "Add Step"
                                </button>
                            </div>
                        </div>

                        <div class="form-buttons">
                            <button type="submit" class="save-btn">
                                {move || if editing_profile.get().is_some() {
                                    "Update Profile"
                                } else {
                                    "Create Profile"
                                }}
                            </button>
                            <button type="button" class="cancel-btn" on:click=cancel_form>
                                "Cancel"
                            </button>
                        </div>
                    </form>
                </div>
            </div>
        </Show>
    }
}
