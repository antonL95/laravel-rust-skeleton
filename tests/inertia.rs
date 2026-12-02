use laravel::testing::prelude::*;

#[laravel::test]
async fn shared_props_include_translations_and_sidebar_state(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_inertia()
        .component("Welcome")
        .equals("sidebarOpen", true)
        .equals("translations.messages.navigation.dashboard", "Dashboard");
}

#[laravel::test]
async fn sidebar_state_cookie_controls_sidebar_open_prop(app: Application) {
    app.get("/")
        .cookie("sidebar_state", "false")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sidebarOpen", false);

    app.get("/")
        .cookie("sidebar_state", "invalid")
        .await
        .assert_ok()
        .assert_inertia()
        .equals("sidebarOpen", true);
}

#[laravel::test]
async fn appearance_cookie_is_applied_and_allow_listed_in_root_view(app: Application) {
    app.get("/")
        .cookie("appearance", "dark")
        .await
        .assert_ok()
        .assert_see("class=\"dark\"")
        .assert_see("const appearance = 'dark';");

    app.get("/")
        .cookie("appearance", "evil'\"<script>")
        .await
        .assert_ok()
        .assert_see("const appearance = 'system';")
        .assert_dont_see("evil");
}

#[laravel::test]
async fn missing_route_renders_inertia_error_page(app: Application) {
    app.get("/does-not-exist")
        .await
        .assert_not_found()
        .assert_inertia()
        .component("Error")
        .equals("error.status", 404);
}
