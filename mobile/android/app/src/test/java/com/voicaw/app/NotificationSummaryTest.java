package com.voicaw.app;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertNull;

import java.util.Arrays;
import java.util.Collections;

import org.junit.Test;

/** The group's summary opens the newest chat's notification (Notifications.newest). */
public class NotificationSummaryTest {
    @Test
    public void opensTheNewest() {
        Notifications.Shown newest = Notifications.newest(Arrays.asList(
            new Notifications.Shown(100, "/dm/1", "Bob"),
            new Notifications.Shown(300, "/guild/2/3", "Carol (#general, Tap Guild)"),
            new Notifications.Shown(200, "/dm/g/abc", "Group")
        ));
        assertEquals("/guild/2/3", newest.url);
    }

    @Test
    public void noneWithoutNotifications() {
        assertNull(Notifications.newest(Collections.emptyList()));
    }
}
