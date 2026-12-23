fn main() {
    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new().commands(&[
                "get_bilibili_rank", "get_library", "get_source_health", "has_linuxdo_boards",
                "list_entries", "ai_recent_entries", "get_entry",
                "add_subscription", "update_entry_state", "delete_subscription",
                "set_subscription_link_only", "update_subscription", "refresh_subscription",
                "refresh_all", "save_progress", "open_bilibili_player",
                "open_external", "show_embedded_site", "position_embedded_site",
                "hide_embedded_site", "set_embedded_site_visible", "toggle_embedded_translation",
                "show_linuxdo_site", "position_linuxdo_site", "set_linuxdo_site_visible", "linuxdo_nav",
                "show_custom_site", "position_custom_site", "set_custom_site_visible", "custom_site_nav", "custom_site_translate", "fetch_url_preview",
                "report_embedded_translation", "import_opml", "export_opml",
                "backup_library", "get_app_info", "translate_html",
                "ai_chat_stream", "ai_list_models", "set_ai_dom_worker_preview", "browser_agent_action", "test_flaresolverr",
                "run_last30days_research", "fetch_briefing_sources",
            ]),
        ),
    )
    .expect("Failed to build Tauri application resources");
}
