pub mod auth;
pub mod users;
pub mod content;
pub mod extensions;
pub mod integrations;
pub mod schedule;
pub mod home;
pub mod list;
pub mod config;
pub mod progress;
pub mod logs;
pub mod i18n;
pub mod playback;
pub mod screenshot;
pub mod dev;
pub mod torrent;
pub mod storage;
pub mod downloads;
#[cfg(feature = "discord-rpc")]
pub mod discord;

const APP_WINDOWS: [&str; 2] = ["main", "extension-ide"];

/// Tauri lets any window call app commands, and the headless ones ("hl-*") show whatever
/// website an extension opens: only our own windows get through.
pub fn generate_handlers() -> impl Fn(tauri::ipc::Invoke) -> bool {
    let commands = all_commands();
    move |invoke| {
        if !APP_WINDOWS.contains(&invoke.message.webview_ref().label()) {
            tracing::warn!(
                window = invoke.message.webview_ref().label(), command = invoke.message.command(),
                "Blocked an app command from a foreign window"
            );
            invoke.resolver.reject("not allowed");
            return true;
        }
        commands(invoke)
    }
}

fn all_commands() -> impl Fn(tauri::ipc::Invoke) -> bool {
    tauri::generate_handler![
        i18n::load_locale,
        logs::get_system_logs, logs::list_log_files, logs::get_log_file, logs::delete_log_file,
        auth::login, auth::register, auth::logout, auth::get_current_profile,
        users::get_all_users, users::get_me, users::update_me, users::delete_me, users::change_password, users::upload_avatar, users::delete_avatar,
        content::merge_content, content::search_local_content, content::get_trending, content::get_content, content::get_content_by_cid, content::update_content, content::search, content::get_relation_tree, content::get_content_items, content::play_content_by_number, content::add_tracker_mapping, content::add_extension_source, content::update_extension_mapping, content::delete_extension_mapping, content::update_tracker_mapping, content::delete_tracker_mapping, content::search_extension, content::get_tracker_tags,
        schedule::get_schedule,
        home::get_home_layout, home::get_default_home_layout, home::save_home_layout, home::reset_home_layout, home::share_home_tab, home::preview_home_tab, home::discover, home::get_unstarted_sequels,
        list::get_list, list::get_single_entry, list::upsert_entry, list::delete_entry, list::get_stats, list::get_entry_history, list::get_activity_feed, list::batch_upsert_entries, list::batch_delete_entries, list::push_to_tracker, list::get_batch_status, list::get_batch_issues, list::resume_sync_lane, list::get_sync_status, list::retry_failed_syncs, list::cancel_batch,
        extensions::get_extensions, extensions::get_extension_filters, extensions::get_extension_settings, extensions::install_extension, extensions::install_lnreader_extension, extensions::install_stremio_addon, extensions::update_extension, extensions::uninstall_extension, extensions::update_extension_settings,
        config::get_user_config, config::patch_user_config,
        progress::get_content_progress, progress::get_continue_watching, progress::update_anime_progress, progress::update_chapter_progress,
        integrations::list_trackers, integrations::add_integration, integrations::remove_integration, integrations::set_sync_enabled,
        playback::initialize_player, playback::shutdown_player, playback::load_stream, playback::toggle_pause, playback::set_paused, playback::set_volume, playback::get_volume, playback::get_muted, playback::set_muted, playback::seek, playback::get_position, playback::get_duration, playback::set_speed, playback::get_chapters, playback::set_chapter, playback::get_tracks, playback::set_audio_track, playback::set_video_track, playback::set_subtitle_track, playback::stop_playback, playback::set_lang_preferences, playback::set_player_options, playback::wait_for_player_ready, playback::get_thumbnail, screenshot::take_screenshot,
        dev::list_dev_extensions, dev::create_dev_extension, dev::read_extension_source, dev::write_extension_source, dev::read_manifest_raw, dev::write_manifest_raw, dev::run_extension_function, dev::delete_dev_extension,
        torrent::search_torrents, torrent::get_magnet, torrent::auto_select_torrent, torrent::start_torrent_stream, torrent::prefetch_torrent_episode, torrent::get_torrent_choice, torrent::list_torrent_episodes, torrent::stop_torrent_stream, torrent::get_torrent_stats,
        storage::get_storage_stats, storage::list_storage_cache, storage::delete_storage_cache_entry, storage::clear_storage_cache, storage::get_storage_cache_dir,
        downloads::enqueue_downloads, downloads::enqueue_episode_downloads, downloads::enqueue_watched_episode, downloads::get_download_queue, downloads::get_saved_titles, downloads::get_title_downloads, downloads::get_finished_downloads, downloads::pause_downloads, downloads::resume_downloads, downloads::retry_downloads, downloads::remove_downloads,
        
        #[cfg(feature = "discord-rpc")]
        discord::set_activity,
        #[cfg(feature = "discord-rpc")]
        discord::clear_activity,
        #[cfg(target_os = "android")]
        crate::auth_webview::auth_webview::auth_webview_open,
        #[cfg(target_os = "android")]
        crate::auth_webview::auth_webview::auth_webview_close,
        #[cfg(mobile)]
        crate::headless::headless_plugin::notify_done,
        #[cfg(mobile)]
        crate::orientation::orientation_plugin::lock_orientation,
        #[cfg(mobile)]
        crate::orientation::orientation_plugin::unlock_orientation,
        #[cfg(mobile)]
        crate::orientation::orientation_plugin::get_current_orientation,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::enter_fullscreen,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::exit_fullscreen,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::set_app_theme,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::get_immersive_brightness,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::set_immersive_brightness,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::get_immersive_volume,
        #[cfg(mobile)]
        crate::immersive::immersive_plugin::set_immersive_volume,
    ]
}