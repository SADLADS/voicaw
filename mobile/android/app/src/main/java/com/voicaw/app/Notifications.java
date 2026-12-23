package com.voicaw.app;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.AudioAttributes;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.service.notification.StatusBarNotification;
import android.util.Log;

import androidx.core.app.NotificationCompat;
import androidx.core.app.NotificationManagerCompat;
import androidx.core.app.Person;
import androidx.core.graphics.drawable.IconCompat;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.ConcurrentHashMap;

/**
 * What the app shows for a push (server/push.js payloads, opened by PushService): messages,
 * calls ringing with Answer and Decline, missed calls; and takes a chat's down once it's read. The words come from the hidden page
 * (NotifyRenderer: previews decrypted there); the push's own title and body if it can't.
 */
final class Notifications {
    private static final String TAG = "VoicawNotify";

    static final String MESSAGES = "messages";
    static final String MENTIONS = "mentions";
    // Calls ring on their own channel with Voicaw's ringtone (res/raw/ringtone.wav, made by
    // mobile/ringtone.mjs). A channel's sound can't be changed once it exists, so the ringtone
    // came with a new id; the old channel (the phone's default ringtone) is deleted.
    static final String CALLS = "calls_ringtone";
    private static final String OLD_CALLS = "calls";
    static final String MISSED_CALLS = "missed_calls";
    static final String ONGOING = "ongoing";
    static final String DOWNLOADS = "downloads";

    static final String EXTRA_URL = "voicaw.url";
    static final String EXTRA_ANSWER = "voicaw.answer";
    static final String EXTRA_ANSWER_UNTIL = "voicaw.answerUntil";
    static final String EXTRA_CALL_ID = "voicaw.callId";

    // Every chat's notification is in one group, under a summary of our own (updateSummary).
    // Left ungrouped, Android bundles an app's notifications itself once there are a few, under a
    // summary that opens the app's launcher intent: tapping that bundle opened whatever chat was
    // last on screen, not one of theirs.
    static final String GROUP = "voicaw.chats";
    private static final String SUMMARY_TAG = "summary";

    // How long a call rings (server/calls.js RING_MS), in case its "missed" push never comes.
    static final long RING_MS = 45_000;
    // A push can arrive late, so its call may have little left to ring, but at least this long
    // (the phone's clock can be off from the server's).
    private static final long MIN_RING_MS = 10_000;
    // How long an Answer button stays good. Android keeps the intent that started the app, and
    // hands it over again if it recreates the app later: that isn't someone answering.
    private static final long ANSWER_VALID_MS = RING_MS + 30_000;
    // The caller's picture mustn't hold up the ringing for long.
    private static final int PICTURE_MS = 3_000;
    private static final int PICTURE_RINGING_MS = 1_500;
    // How long a call that stopped ringing is remembered.
    private static final long STOPPED_KEEP_MS = 2 * 60_000;
    // How long the page may take to word a notification (calls ring sooner, with the push's
    // own words if need be).
    private static final long RENDER_MS = 8_000;
    private static final long RENDER_CALL_MS = 3_000;

    // The caller's picture for the ringing screen, by call id.
    static final Map<String, Bitmap> callerPictures = new ConcurrentHashMap<>();
    // Calls that stopped ringing here, by id, with when: pushes aren't delivered in order, and
    // the page can answer before the push even arrives, so one may turn up afterwards.
    private static final Map<String, Long> stoppedCalls = new ConcurrentHashMap<>();

    private Notifications() {}

    static void createChannels(Context context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return;
        NotificationManager manager = context.getSystemService(NotificationManager.class);
        NotificationChannel messages = new NotificationChannel(MESSAGES, context.getString(R.string.channel_messages), NotificationManager.IMPORTANCE_HIGH);
        messages.setDescription(context.getString(R.string.channel_messages_description));
        NotificationChannel mentions = new NotificationChannel(MENTIONS, context.getString(R.string.channel_mentions), NotificationManager.IMPORTANCE_HIGH);
        mentions.setDescription(context.getString(R.string.channel_mentions_description));
        NotificationChannel calls = new NotificationChannel(CALLS, context.getString(R.string.channel_calls), NotificationManager.IMPORTANCE_HIGH);
        calls.setDescription(context.getString(R.string.channel_calls_description));
        calls.setSound(
            Uri.parse("android.resource://" + context.getPackageName() + "/" + R.raw.ringtone),
            new AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_NOTIFICATION_RINGTONE)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()
        );
        calls.enableVibration(true);
        calls.setVibrationPattern(new long[] { 0, 1000, 1000 });
        calls.setLockscreenVisibility(Notification.VISIBILITY_PUBLIC);
        NotificationChannel missed = new NotificationChannel(MISSED_CALLS, context.getString(R.string.channel_missed_calls), NotificationManager.IMPORTANCE_DEFAULT);
        NotificationChannel ongoing = new NotificationChannel(ONGOING, context.getString(R.string.channel_ongoing), NotificationManager.IMPORTANCE_LOW);
        ongoing.setDescription(context.getString(R.string.channel_ongoing_description));
        ongoing.setShowBadge(false);
        // A file just saved: in the shade and the status bar, without a sound (it was asked for).
        NotificationChannel downloads = new NotificationChannel(DOWNLOADS, context.getString(R.string.channel_downloads), NotificationManager.IMPORTANCE_DEFAULT);
        downloads.setDescription(context.getString(R.string.channel_downloads_description));
        downloads.setSound(null, null);
        downloads.setShowBadge(false);
        manager.createNotificationChannels(java.util.Arrays.asList(messages, mentions, calls, missed, ongoing, downloads));
        if (manager.getNotificationChannel(OLD_CALLS) != null) manager.deleteNotificationChannel(OLD_CALLS);
    }

    /** A push has arrived (on PushService's thread: may block). What became of it goes in PushLog. */
    static void handlePush(Context context, JSONObject payload) {
        String type = payload.optString("type");
        try {
            createChannels(context);
            String callId = payload.optString("callId", null);
            if ("call_stop".equals(type)) {
                if (callId != null) stopRinging(context, callId);
                PushLog.add(context, type, "stopped ringing");
                return;
            }
            if ("notification_clear".equals(type)) {
                // Their chat was read or shown (here or on another device): these notifications go.
                JSONArray tags = payload.optJSONArray("tags");
                int count = tags == null ? 0 : tags.length();
                for (int i = 0; i < count; i++) NotificationManagerCompat.from(context).cancel(tags.optString(i), 0);
                updateSummary(context);
                PushLog.add(context, type, "took down " + count);
                return;
            }
            boolean ringing = "call".equals(type) && payload.optBoolean("ringing") && callId != null;
            if (ringing && hasStopped(callId)) {
                PushLog.add(context, "call (ringing)", "dropped: it had already stopped");
                return;
            }
            if ("call".equals(type) && !ringing && callId != null) stopRinging(context, callId);
            JSONObject rendered = render(context, payload, ringing ? RENDER_CALL_MS : RENDER_MS);
            // A reaction the page says not to show (a poll vote, or one it can't open). One in an
            // encrypted chat the page couldn't word in time goes too: the push's own text can't
            // tell a vote from an emoji (a guild's can: the server leaves votes out).
            boolean encryptedReaction = "reaction".equals(type) && !"guild".equals(payload.optString("chat"));
            if (rendered != null && rendered.optBoolean("skip") || encryptedReaction && rendered == null) {
                PushLog.add(context, type, rendered == null ? "dropped; the page couldn't word it" : "dropped (not one to show)");
                return;
            }
            String outcome = ringing ? showRinging(context, payload, rendered, callId) : showMessage(context, payload, rendered);
            PushLog.add(context, ringing ? "call (ringing)" : type, rendered == null ? outcome + "; the page couldn't word it" : outcome);
        } catch (Exception e) {
            Log.e(TAG, "Couldn't show a push", e);
            PushLog.add(context, type, "error: " + e);
        }
    }

    private static JSONObject render(Context context, JSONObject payload, long timeoutMs) {
        try {
            JSONObject request = new JSONObject().put("type", "render").put("payload", payload);
            return NotifyRenderer.get(context).run(request, timeoutMs);
        } catch (Exception e) {
            return null;
        }
    }

    private static String text(JSONObject rendered, JSONObject payload, String key, String fallback) {
        if (rendered != null && !rendered.optString(key).isEmpty()) return rendered.optString(key);
        String own = payload.optString(key);
        return own.isEmpty() ? fallback : own;
    }

    private static String label(JSONObject rendered, String key, String fallback) {
        JSONObject labels = rendered == null ? null : rendered.optJSONObject("labels");
        String label = labels == null ? "" : labels.optString(key);
        return label.isEmpty() ? fallback : label;
    }

    private static String tagOf(JSONObject payload) {
        String tag = payload.optString("tag");
        return tag.isEmpty() ? payload.optString("type", "voicaw") : tag;
    }

    /** Opens the app at `url` (a path such as /dm/5), with the app's IntentKey. */
    static Intent openApp(Context context, String url) {
        return new Intent(context, MainActivity.class)
            .setAction(Intent.ACTION_VIEW)
            .putExtra(EXTRA_URL, url)
            .putExtra(IntentKey.EXTRA, IntentKey.get(context))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
    }

    private static Bundle urlExtra(String url) {
        Bundle extras = new Bundle();
        extras.putString(EXTRA_URL, url);
        return extras;
    }

    /** A chat's notification in the shade: when it was posted, the page it opens, its title. */
    static final class Shown {
        final long postedAt;
        final String url;
        final CharSequence title;

        Shown(long postedAt, String url, CharSequence title) {
            this.postedAt = postedAt;
            this.url = url;
            this.title = title;
        }
    }

    /** The newest of them (the summary opens its chat), or null if there are none. */
    static Shown newest(List<Shown> shown) {
        Shown newest = null;
        for (Shown each : shown) if (newest == null || each.postedAt > newest.postedAt) newest = each;
        return newest;
    }

    /**
     * Puts the group's summary up to date with the chats' notifications still in the shade, or
     * takes it down once there are none. Tapping it (the group collapsed) opens the newest one's
     * chat; it isn't auto-cancelled, since Android would take the whole group down with it, so the
     * others stay until they're read. Called whenever one is shown or taken down, and when the
     * app comes to the front (a tapped notification goes by itself, leaving the summary).
     */
    static void updateSummary(Context context) {
        try {
            List<Shown> shown = new ArrayList<>();
            for (StatusBarNotification each : context.getSystemService(NotificationManager.class).getActiveNotifications()) {
                Notification notification = each.getNotification();
                if (!GROUP.equals(notification.getGroup()) || (notification.flags & Notification.FLAG_GROUP_SUMMARY) != 0) continue;
                String url = notification.extras.getString(EXTRA_URL);
                if (url == null) continue;
                shown.add(new Shown(each.getPostTime(), url, notification.extras.getCharSequence(Notification.EXTRA_TITLE)));
            }
            Shown newest = newest(shown);
            if (newest == null) {
                NotificationManagerCompat.from(context).cancel(SUMMARY_TAG, 0);
                return;
            }
            NotificationCompat.InboxStyle lines = new NotificationCompat.InboxStyle();
            for (Shown each : shown) if (each.title != null) lines.addLine(each.title);
            NotificationCompat.Builder builder = new NotificationCompat.Builder(context, MESSAGES)
                .setSmallIcon(R.drawable.ic_notification)
                .setColor(context.getColor(R.color.notification))
                .setContentTitle(newest.title)
                .setStyle(lines)
                .setGroup(GROUP)
                .setGroupSummary(true)
                // Only the chats' own notifications alert, never the summary.
                .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
                .setSilent(true)
                .setCategory(NotificationCompat.CATEGORY_MESSAGE)
                .setContentIntent(PendingIntent.getActivity(context, SUMMARY_TAG.hashCode(), openApp(context, newest.url), flags()));
            post(context, SUMMARY_TAG, MESSAGES, builder.build());
        } catch (Exception e) {
            Log.w(TAG, "Couldn't update the notifications' summary", e);
        }
    }

    static int flags() {
        return PendingIntent.FLAG_UPDATE_CURRENT | PendingIntent.FLAG_IMMUTABLE;
    }

    private static String showMessage(Context context, JSONObject payload, JSONObject rendered) {
        String type = payload.optString("type");
        String tag = tagOf(payload);
        String title = text(rendered, payload, "title", "Voicaw");
        String body = text(rendered, payload, "body", "");
        String url = text(rendered, payload, "url", "/");
        String channel = "call".equals(type) ? MISSED_CALLS : "guild".equals(type) ? MENTIONS : MESSAGES;
        NotificationCompat.Builder builder = new NotificationCompat.Builder(context, channel)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.notification))
            .setContentTitle(title)
            .setContentText(body)
            .setStyle(new NotificationCompat.BigTextStyle().bigText(body))
            .setAutoCancel(true)
            .setCategory("call".equals(type) ? NotificationCompat.CATEGORY_MISSED_CALL : NotificationCompat.CATEGORY_MESSAGE)
            .setPriority(NotificationCompat.PRIORITY_HIGH)
            .setGroup(GROUP)
            .addExtras(urlExtra(url))
            .setContentIntent(PendingIntent.getActivity(context, tag.hashCode(), openApp(context, url), flags()));
        long timestamp = payload.optLong("timestamp", 0);
        if (timestamp > 0) builder.setWhen(timestamp * 1000).setShowWhen(true);
        // As on the web: while the app is open, its own sound plays instead. Not for the test
        // (Settings → Notifications), which is there to show what a notification looks like.
        boolean silent = MainActivity.isInForeground() && !"test".equals(type);
        if (silent) builder.setSilent(true);
        Bitmap picture = loadPicture(context, rendered != null ? rendered.optString("icon", null) : null, PICTURE_MS);
        if (picture != null) builder.setLargeIcon(picture);
        String posted = post(context, tag, channel, builder.build());
        if (posted == null) updateSummary(context);
        return posted == null ? (silent ? "shown silently (the app was open)" : "shown") : posted;
    }

    private static String showRinging(Context context, JSONObject payload, JSONObject rendered, String callId) {
        String tag = "call-" + callId;
        boolean group = payload.has("groupId");
        String title = text(rendered, payload, "title", label(rendered, group ? "groupCall" : "incomingCall", "Voicaw"));
        String body = text(rendered, payload, "body", label(rendered, "incomingCall", ""));
        String url = text(rendered, payload, "url", "/");
        Bitmap picture = loadPicture(context, rendered != null ? rendered.optString("icon", null) : null, PICTURE_RINGING_MS);
        // Answered in the page while the words and the picture were being fetched.
        if (hasStopped(callId)) return "dropped: it had already stopped";
        if (picture != null) callerPictures.put(callId, picture);

        Intent screen = new Intent(context, IncomingCallActivity.class)
            .putExtra(EXTRA_CALL_ID, callId)
            .putExtra(EXTRA_URL, url)
            .putExtra(IncomingCallActivity.EXTRA_TITLE, title)
            .putExtra(IncomingCallActivity.EXTRA_BODY, body)
            .putExtra(IncomingCallActivity.EXTRA_ANSWER_LABEL, label(rendered, "answer", context.getString(R.string.answer)))
            .putExtra(IncomingCallActivity.EXTRA_DECLINE_LABEL, label(rendered, "decline", context.getString(R.string.decline)))
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_NO_USER_ACTION);
        PendingIntent fullScreen = PendingIntent.getActivity(context, tag.hashCode(), screen, flags());
        PendingIntent answer = PendingIntent.getActivity(context, tag.hashCode() + 1, answerIntent(context, callId, url), flags());
        PendingIntent decline = PendingIntent.getBroadcast(
            context, tag.hashCode() + 2,
            new Intent(context, CallActionReceiver.class).setAction(CallActionReceiver.DECLINE).putExtra(EXTRA_CALL_ID, callId),
            flags()
        );
        Person.Builder caller = new Person.Builder().setName(title).setImportant(true);
        if (picture != null) caller.setIcon(IconCompat.createWithBitmap(picture));

        NotificationCompat.Builder builder = new NotificationCompat.Builder(context, CALLS)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.notification))
            .setContentTitle(title)
            .setContentText(body)
            .setCategory(NotificationCompat.CATEGORY_CALL)
            .setPriority(NotificationCompat.PRIORITY_MAX)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setOngoing(true)
            .setAutoCancel(false)
            .setTimeoutAfter(ringLeft(payload))
            .setContentIntent(fullScreen)
            .setFullScreenIntent(fullScreen, true)
            .setStyle(NotificationCompat.CallStyle.forIncomingCall(caller.build(), decline, answer));
        if (picture != null) builder.setLargeIcon(picture);
        Notification notification = builder.build();
        // Rings until answered, declined or stopped, not just once.
        notification.flags |= Notification.FLAG_INSISTENT;
        String posted = post(context, tag, CALLS, notification);
        if (posted != null) return posted;
        boolean fullScreenAllowed = Build.VERSION.SDK_INT < 34
            || context.getSystemService(NotificationManager.class).canUseFullScreenIntent();
        return fullScreenAllowed ? "ringing" : "ringing (as a notification: full screen not allowed)";
    }

    /** How much of its ringing time a call has left, going by when the server sent its push. */
    private static long ringLeft(JSONObject payload) {
        long sent = payload.optLong("timestamp", 0) * 1000;
        if (sent <= 0) return RING_MS;
        return Math.max(MIN_RING_MS, Math.min(RING_MS, RING_MS - (System.currentTimeMillis() - sent)));
    }

    /** Opens the app and answers `callId` (useAndroidApp's `callAction`). */
    static Intent answerIntent(Context context, String callId, String url) {
        return openApp(context, url)
            .putExtra(EXTRA_ANSWER, callId)
            .putExtra(EXTRA_ANSWER_UNTIL, System.currentTimeMillis() + ANSWER_VALID_MS);
    }

    /** Whether the call has stopped ringing on this phone (so it mustn't start). */
    static boolean hasStopped(String callId) {
        return stoppedCalls.containsKey(callId);
    }

    /** The call stopped ringing on this phone: its notification and ringing screen go. */
    static void stopRinging(Context context, String callId) {
        long now = System.currentTimeMillis();
        stoppedCalls.values().removeIf((at) -> now - at > STOPPED_KEEP_MS);
        stoppedCalls.put(callId, now);
        NotificationManagerCompat.from(context).cancel("call-" + callId, 0);
        callerPictures.remove(callId);
        IncomingCallActivity.finishFor(callId);
    }

    /**
     * "Download complete" for a file just saved to Downloads (Downloads.finish's `uri`), the
     * page's words (`title` the file's name); tapping it opens the file in the app for its type,
     * or the phone's Downloads if none takes it. Returns whether it went up.
     */
    static boolean showDownload(Context context, Uri uri, String mime, String title, String body) {
        Intent view = new Intent(Intent.ACTION_VIEW)
            .setDataAndType(uri, mime)
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION | Intent.FLAG_ACTIVITY_NEW_TASK);
        if (view.resolveActivity(context.getPackageManager()) == null) {
            view = new Intent(android.app.DownloadManager.ACTION_VIEW_DOWNLOADS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
        }
        String tag = "download-" + uri;
        NotificationCompat.Builder builder = new NotificationCompat.Builder(context, DOWNLOADS)
            .setSmallIcon(R.drawable.ic_notification)
            .setColor(context.getColor(R.color.notification))
            .setContentTitle(title)
            .setContentText(body)
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_STATUS)
            .setContentIntent(PendingIntent.getActivity(context, tag.hashCode(), view, flags()));
        return post(context, tag, DOWNLOADS, builder.build()) == null;
    }

    /** Shows it; null if it went up, else why it couldn't (for PushLog). */
    private static String post(Context context, String tag, String channel, Notification notification) {
        NotificationManagerCompat manager = NotificationManagerCompat.from(context);
        if (!manager.areNotificationsEnabled()) return "not shown: notifications are off for the app";
        NotificationChannel settings = context.getSystemService(NotificationManager.class).getNotificationChannel(channel);
        if (settings != null && settings.getImportance() == NotificationManager.IMPORTANCE_NONE) {
            return "not shown: \"" + settings.getName() + "\" notifications are off";
        }
        try {
            manager.notify(tag, 0, notification);
            return null;
        } catch (SecurityException e) {
            Log.w(TAG, "Notifications aren't allowed", e);
            return "not shown: not allowed (" + e.getMessage() + ")";
        }
    }

    /** A picture for the notification (a profile picture), or null. */
    private static Bitmap loadPicture(Context context, String url, int timeoutMs) {
        if (url == null || url.isEmpty()) return null;
        try {
            Uri uri = Uri.parse(url);
            InputStream in;
            if ("localhost".equals(uri.getHost())) {
                in = context.getAssets().open("public" + uri.getPath());
            } else if ("https".equals(uri.getScheme())) {
                HttpURLConnection connection = (HttpURLConnection) new URL(url).openConnection();
                connection.setConnectTimeout(timeoutMs);
                connection.setReadTimeout(timeoutMs);
                if (connection.getResponseCode() != 200 || connection.getContentLength() > 2_000_000) return null;
                in = connection.getInputStream();
            } else {
                return null;
            }
            try (InputStream stream = in) {
                Bitmap bitmap = BitmapFactory.decodeStream(stream);
                if (bitmap == null) return null;
                int size = Math.min(256, Math.min(bitmap.getWidth(), bitmap.getHeight()));
                return Bitmap.createScaledBitmap(bitmap, size, size, true);
            }
        } catch (Exception e) {
            Log.w(TAG, "No picture for the notification", e);
            return null;
        }
    }
}
