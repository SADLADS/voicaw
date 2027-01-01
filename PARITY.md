# PARITY.md

Everything today's app does, to tick off as the native Rust app (`native/`) gets it. Made
2026-12-23 from `client/src`; since 2026-12-24 it's the checklist for the native app. **The plan,
the order and the rules are in `NATIVE.md`: read that first.**

This file is about 900 KB: never read it whole. Find the part you need, and read only that:
`grep -n '^## \|^### ' PARITY.md`, or `grep -n 'moduleName' PARITY.md`.

## How to read it

- **missing**: the native app doesn't do it. **partial**: some of it does, or its logic is in the
  Rust core (`client/core`) but not in the native app yet. **done**: it works in the native app and
  was checked as the row says. **n/a**: it can't apply to an installed app; say why in the row.
- Source paths are relative to `client/src/`. Below "Phase" headings there is one section per
  JavaScript module, in an order where a module comes after the ones it needs.
- "Verify" names the test of today's app: *unit* is the module's Vitest file, a script name is in
  `e2e/`, *by hand* means nothing tests it. For the native app each needs its own check: the same
  cases in a Rust test, shared test vectors, or driving the window (`NATIVE.md`, Checking).
- Change a row's status in the same commit as the code that earns it. Never mark a row done
  because it probably works.

## Limits

Found by a script and sorted by hand. Edge cases are the names of today's tests and the conditions
in the code's comments, so one nobody wrote down isn't here: read the JavaScript source while
porting. Test and script names were matched by text: where to look first, not proof. Styling isn't
listed: compare each screen with today's in all six themes. Main-process features of the desktop
app are listed only where the page uses them: also read `electron/` and
`docs/desktop-and-site.md`.

## Routes

| Path | What | React source | Status | Verify |
|---|---|---|---|---|
| `/` | Logged in: the last chat open (`lastChat`), else `/dm`. Logged out: the login page | `App.jsx` | done | `node e2e/lastchat.mjs`, `node e2e/smoke.mjs` |
| `/dm` | The DM list; on a computer the newest conversation, else Friends | `components/Dm.jsx` | done | `node e2e/friends.mjs`, `node e2e/panes.mjs` |
| `/dm/:id` | A DM with a person | `components/Dm.jsx` | partial | `node e2e/smoke.mjs`, `Dm.test.jsx` |
| `/dm/notes` | Your notes | `components/Notes.jsx` | partial | `node e2e/notes.mjs` |
| `/dm/friends` | Friends | `components/Friends.jsx` | done | `node e2e/friends.mjs` |
| `/dm/g/:groupId` | A group DM | `components/group/GroupDm.jsx` | missing | `node e2e/groups.mjs` |
| `/dm/b/:dmId` | A conversation with a bot | `components/BotDm.jsx` | done | `node e2e/botdms.mjs` |
| `/guild/:guildId/:channelId?` | A guild, by its channel's kind: text, voice, list, documents. No channel: the one last open there | `components/guild/GuildView.jsx` | missing | `node e2e/guildswipe.mjs`, `GuildView.test.jsx` |
| `/invite/:code` | An invite to a guild (logged out: the login page first, then the invite) | `components/guild/InvitePage.jsx` | missing | `node e2e/invites.mjs`, `node e2e/vanity.mjs` |
| `/join/:code` | An invite to the app: the sign-up form with it filled in (logged in: goes to `/`) | `App.jsx` | missing | `App.test.jsx`, by hand with an invite from Settings → Admin |
| `/settings/*` | Settings: a page per category, `#subsection` scrolls to one | `components/Settings.jsx` | missing | `node e2e/devices.mjs`, `Settings.test.jsx` |
| `/developers` | Your applications | `components/developers/DeveloperPortal.jsx` | missing | `node e2e/bots.mjs` |
| `/developers/applications/:appId` | One application | `components/developers/ApplicationPage.jsx` | missing | `node e2e/bots.mjs`, `node e2e/login.mjs` |
| `/oauth2/authorize` | Adding a bot to a guild, or Login with Voicaw (logged out: the login page first) | `components/developers/AuthorizePage.jsx` | missing | `node e2e/login.mjs`, `node e2e/bots.mjs` |
| `*` | Anything else goes to `/` | `App.jsx` | missing | by hand: open `/nonsense` |

### Before and around the routes

| Behaviour | React source | Status | Verify |
|---|---|---|---|
| Loading, with a saved login: nothing but a wait until the profile answers (or times out) | `AuthProvider.jsx` | missing | `AuthProvider.test.jsx` |
| The server can't be reached: keeps the login, opens the offline copy if there is one, retries, offers Log out | `AuthProvider.jsx` | missing | `node e2e/offline.mjs`, `node e2e/logoutoffline.mjs` |
| `/config` retried after 2 s, doubling to 30 s, and at once on `online` | `App.jsx` | missing | `App.test.jsx`, or by hand: start with the API stopped |
| Terms not accepted: only the terms | `components/TermsGate.jsx` | missing | `node e2e/terms.mjs` |
| Account awaiting approval: only that page, which opens the app by itself once approved | `components/PendingApproval.jsx` | missing | `PendingApproval.test.jsx` |
| Logged out from another device, account deleted or suspended: back to login, a suspension says why once | `utils/ws-client.js` | missing | `node e2e/devices.mjs`, `node e2e/moderation.mjs` |
| Another tab logged in or out: this one reloads onto the login that is saved now | `utils/loginToken.js` | missing | `node e2e/stalelogout.mjs`, `node e2e/tokenrevert.mjs` |
| Page opened from a file: hash addresses instead of paths | `App.jsx` | missing | by hand in the desktop app |
| Phones: Back goes chat, then list, then out of the app | `utils/phoneHistory.js` | missing | `node e2e/back.mjs` |
| A clicked notification moves the open page (service worker `navigate` message) | `App.jsx` | missing | by hand: click a web push |
| Mounted over every page: title bar, menus, safety dialogs, update banner, downloads, offline banner, two-factor alert, toasts, picture-link account check, image viewer, reader | `App.jsx` | missing | `node e2e/menus.mjs`, `node e2e/openimage.mjs` |

### State in the address

| Part | What | React source | Status | Verify |
|---|---|---|---|---|
| `?thread=<id>` | A thread beside its channel | `components/guild/GuildView.jsx` | done | `node e2e/threads.mjs` |
| `&full=1` | The thread takes the whole page (computer) | `components/guild/GuildView.jsx` | done | `node e2e/threads.mjs` |
| `?chat=1` | A voice channel's chat open | `components/guild/GuildView.jsx` | done | `node e2e/voicechat.mjs` |
| `?event=<id>&on=<date>` | An event's page, at one occurrence | `components/guild/GuildSidebar.jsx` | missing | `node e2e/applinks.mjs`, `node e2e/occurrences.mjs` |
| `?task=<id>` | A task's details | `components/guild/ListChannelView.jsx` | missing | `ListChannelView.test.jsx` |
| `?doc=<id>&edit=1` | A document, or its editor | `components/documents/DocChannelView.jsx` | missing | `DocChannelView.test.jsx` |
| Picture link parameters (chat, message, file, account) | The desktop app's Open Image | `utils/imageLink.js` | missing | `node e2e/openimage.mjs` |
| `?kbdebug` | Keyboard numbers on screen, for debugging | `components/EmojiPicker.jsx` | missing | by hand |
| `#<subsection>` on `/settings` | Scrolls to a subsection | `components/Settings.jsx` | missing | `Settings.test.jsx` |
| History state `jumpToMessage` | Scrolls to a message once loaded, once | `hooks/useLocationJump.js` | missing | `node e2e/videocorner.mjs` |
| History state `restoredChat` | The last chat, reopened at start | `components/Layout.jsx` | partial | `node e2e/lastchat.mjs` |
| History state `token` | A new application's token, shown once | `components/developers/ApplicationPage.jsx` | missing | `node e2e/bots.mjs` |

## API calls

In the order of the phases below. “Verify” names a client test that calls or stands in for it, then a server test holding the server to the contract.

| Method | Path | Called by | React source | Status | Verify |
|---|---|---|---|---|---|
| `GET` | `/sessions` | Devices: the list | `components/DeviceSettings.jsx` | missing | `components/DeviceSettings.test.jsx`, `node e2e/devices.mjs` |
| `DELETE` | `/sessions/:id` | Devices: log one out | `components/DeviceSettings.jsx` | missing | `components/DeviceSettings.test.jsx`, `node e2e/devices.mjs` |
| `DELETE` | `/sessions` | Devices: log all others out | `components/DeviceSettings.jsx` | missing | `components/DeviceSettings.test.jsx`, `node e2e/devices.mjs` |
| `GET` | `/group-dms` | `fetchGroups` | `services/groupService.js`:7 | missing | `components/Layout.test.jsx`, server `account.test.js` |
| `GET` | `/group-dms/:groupId` | `fetchGroup` | `services/groupService.js`:12 | missing | `services/groupKeys.test.js`, server `account.test.js` |
| `POST` | `/group-dms` | `createGroupRequest` | `services/groupService.js`:16 | missing | `services/groupKeys.test.js`, server `account.test.js` |
| `PATCH` | `/group-dms/:groupId` | `patchGroupName` | `services/groupService.js`:22 | missing | `services/groupKeys.test.js`, server `account.test.js` |
| `GET` | `/group-dms/:groupId/pictures/:pictureId` | `fetchGroupPicture` | `services/groupService.js`:27 | partial | server `groupDms.test.js` |
| `POST` | `/group-dms/:groupId/log` | `postLogEntry` | `services/groupService.js`:31 | missing | `services/groupKeys.test.js`, server `account.test.js` |
| `POST` | `/group-dms/:groupId/epochs` | `postEpoch` | `services/groupService.js`:35 | missing | `services/groupKeys.test.js`, server `groupDms.test.js` |
| `GET` | `/group-dms/:groupId/messages` | `fetchGroupMessages` | `services/groupService.js`:39 | missing | `hooks/loadingRace.test.jsx`, server `groupDms.test.js` |
| `POST` | `/group-dms/:groupId/messages/ranges` | `fetchGroupMessageRanges` | `services/groupService.js`:44 | missing | server `groupDms.test.js` |
| `POST` | `/group-dms/:groupId/messages` | `sendGroupMessage` | `services/groupService.js`:49 | missing | server `groupDms.test.js` |
| `PUT` | `/group-dm-messages/:messageId` | `editGroupMessage` | `services/groupService.js`:53 | missing | server `groupDms.test.js` |
| `GET` | `/group-dm-messages/:messageId/edits` | `fetchGroupEditHistory` | `services/groupService.js`:59 | missing | server `groupDms.test.js` |
| `PUT` | `/group-dm-messages/:messageId/link-previews` | `setGroupLinkPreviews` | `services/groupService.js`:64 | partial | `services/chatSend.test.js`, server `groupDms.test.js` |
| `DELETE` | `/group-dm-messages/:messageId` | `deleteGroupMessage` | `services/groupService.js`:68 | missing | server `groupDms.test.js` |
| `POST` | `/group-dm-messages/:messageId/reactions` | `addGroupReaction` | `services/groupService.js`:72 | missing | server `groupDms.test.js` |
| `DELETE` | `/group-dm-reactions/:reactionId` | `removeGroupReaction` | `services/groupService.js`:76 | missing | server `groupDms.test.js` |
| `POST` | `/group-dms/:groupId/read` | `markGroupRead` | `services/groupService.js`:81 | missing | `hooks/loadingRace.test.jsx`, server `groupDms.test.js` |
| `POST` | `/group-dms/:groupId/read` | `markGroupReadToLatest` | `services/groupService.js`:86 | done | `components/DmMenu.test.jsx`, server `groupDms.test.js` |
| `GET` | `/group-dms/:groupId/pins` | `fetchGroupPins` | `services/groupService.js`:90 | missing | server `groupDms.test.js` |
| `POST` | `/initiatelogin` | `logIn` | `services/authService.js`:67 | missing | `components/Login.test.jsx`, server `account.test.js` |
| `POST` | `/initiateregister` | `registerPassword` | `services/authService.js`:129 | missing | `components/Login.test.jsx`, server `auth.test.js` |
| `POST` | `/initiatelogin` | `unlockWithPassword` | `services/authService.js`:208 | missing | `components/Login.test.jsx`, server `account.test.js` |
| `POST` | `/change-password` | `changePassword` | `services/authService.js`:228 | missing | `components/AccountSecuritySettings.test.jsx`, server `recovery.test.js` |
| `POST` | `/two-factor/enable` | `enableTwoFactor` | `services/authService.js`:280 | missing | `components/TwoFactorSettings.test.jsx`, server `twoFactor.test.js` |
| `POST` | `/two-factor/disable` | `disableTwoFactor` | `services/authService.js`:285 | missing | `components/TwoFactorSettings.test.jsx`, server `twoFactor.test.js` |
| `POST` | `/two-factor/backup-codes` | `newBackupCodes` | `services/authService.js`:291 | missing | `components/TwoFactorSettings.test.jsx`, server `twoFactor.test.js` |
| `DELETE` | `/account` | `deleteAccount` | `services/authService.js`:309 | missing | `components/DeleteAccountSettings.test.jsx`, server `account.test.js` |
| `POST` | `/recover/start` | `startRecovery` | `services/authService.js`:335 | missing | `components/Login.test.jsx`, server `recovery.test.js` |
| `POST` | `/guilds/:guildId/channels/:channelId/voice` | `fetchVoiceToken` | `services/voiceService.js`:7 | missing | `voice/voiceClient.test.js`, server `botVoice.test.js` |
| `PUT` | `/voice/state` | `saveVoiceState` | `services/voiceService.js`:11 | missing | `voice/voiceClient.test.js`, server `soundboard.test.js` |
| `PUT` | `/voice/watching` | `saveWatching` | `services/voiceService.js`:17 | missing | `voice/voiceClient.test.js`, server `calls.test.js` |
| `PUT` | `/guilds/:guildId/voice/members/:userId` | `moveVoiceMember` | `services/voiceService.js`:23 | done | `components/guild/GuildSidebar.test.jsx`, server `voice.test.js` |
| `DELETE` | `/voice` | `leaveVoiceChannel` | `services/voiceService.js`:27 | missing | `voice/voiceClient.test.js`, server `voice.test.js` |
| `GET` | `/voice/regions` | `fetchVoiceRegions` | `services/voiceService.js`:32 | done | server `voiceRegions.test.js` |
| `GET` | `/dms-list` | `fetchUsersList` | `services/dmService.js`:4 | missing | `services/dmService.test.js`, server `account.test.js` |
| `GET` | `/dm-messages/:userId` | `fetchMessagesForUser` | `services/dmService.js`:9 | missing | `services/dmService.test.js`, server `account.test.js` |
| `POST` | `/dm-messages/:userId/ranges` | `fetchMessageRanges` | `services/dmService.js`:16 | missing | `hooks/useConversation.test.jsx`, server `dm.test.js` |
| `POST` | `/dm-send` | `sendMessageToUser` | `services/dmService.js`:23 | missing | `services/dmService.test.js`, server `account.test.js` |
| `POST` | `/dm-mark-read/:userId` | `markMessagesRead` | `services/dmService.js`:35 | done | `services/dmService.test.js`, server `dm.test.js` |
| `GET` | `/conversation-settings` | `fetchConversationSettings` | `services/dmService.js`:41 | missing | `components/Layout.test.jsx`, server `conversationSettings.test.js` |
| `PUT` | `/conversation-settings/:kind/:target` | `setConversationSetting` | `services/dmService.js`:46 | done | `components/DmMenu.test.jsx`, server `botDms.test.js` |
| `POST` | `/dm-reactions` | `addReaction` | `services/dmService.js`:50 | missing | `components/Dm.test.jsx`, server `blocks.test.js` |
| `DELETE` | `/dm-reactions/:reactionId` | `removeReaction` | `services/dmService.js`:55 | missing | `components/Dm.test.jsx`, server `reactions.test.js` |
| `PUT` | `/update-message/:messageId` | `editMessage` | `services/dmService.js`:60 | missing | `components/Dm.test.jsx`, server `blocks.test.js` |
| `GET` | `/dm-messages/:messageId/edits` | `fetchEditHistory` | `services/dmService.js`:66 | missing | `hooks/useConversation.test.jsx`, server `editHistory.test.js` |
| `PUT` | `/dm-messages/:messageId/link-previews` | `setLinkPreviews` | `services/dmService.js`:71 | partial | `hooks/useConversation.test.jsx`, server `blocks.test.js` |
| `DELETE` | `/messages/:messageId` | `deleteMessage` | `services/dmService.js`:75 | missing | `components/Dm.test.jsx`, server `blocks.test.js` |
| `GET` | `/dm-pins/:userId` | `fetchPins` | `services/dmService.js`:80 | missing | `components/Dm.test.jsx`, server `pins.test.js` |
| `GET` | `/dm-calls/current` | `fetchCurrentCall` | `services/callService.js`:7 | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `POST` | `/dm-calls` | `startCallRequest` | `services/callService.js`:12 | partial | `voice/callClient.test.js`, server `blocks.test.js` |
| `POST` | `/dm-calls/:callId/accept` | `acceptCallRequest` | `services/callService.js`:17 | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `POST` | `/dm-calls/:callId/decline` | `declineCallRequest` | `services/callService.js`:21 | partial | `android/notifyPage.test.js`, server `calls.test.js` |
| `DELETE` | `/dm-calls/:callId` | `hangUpRequest` | `services/callService.js`:25 | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `POST` | `/group-dms/:groupId/call` | `startGroupCallRequest` | `services/callService.js`:30 | done | server `groupDms.test.js` |
| `GET` | `/upload_file` | `putEncrypted` | `services/attachmentUpload.js`:43 | done | server `groupDms.test.js` |
| `POST` | `/upload_file/multipart` | `putInParts` | `services/attachmentUpload.js`:54 | done | `services/attachmentUpload.test.js`, server `misc.test.js` |
| `POST` | `/upload_file/multipart/:name/parts/:index` | `sendPart` | `services/attachmentUpload.js`:67 | done | server `misc.test.js` |
| `POST` | `/upload_file/multipart/:name/complete` | `putInParts` | `services/attachmentUpload.js`:90 | done | `services/attachmentUpload.test.js`, server `misc.test.js` |
| `DELETE` | `/upload_file/multipart/:name` | `putInParts` | `services/attachmentUpload.js`:93 | done | `services/attachmentUpload.test.js`, server `misc.test.js` |
| `GET` | `/guilds` | `fetchGuilds` | `services/guildService.js`:8 | missing | `components/Layout.test.jsx`, server `account.test.js` |
| `GET` | `/guilds/:guildId` | `fetchGuild` | `services/guildService.js`:13 | missing | `components/Layout.test.jsx`, server `account.test.js` |
| `POST` | `/guilds` | `createGuild` | `services/guildService.js`:17 | missing | `utils/api.test.js`, server `account.test.js` |
| `PATCH` | `/guilds/:guildId` | `updateGuild` | `services/guildService.js`:21 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `account.test.js` |
| `DELETE` | `/guilds/:guildId` | `deleteGuild` | `services/guildService.js`:25 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `account.test.js` |
| `POST` | `/guilds/:guildId/transfer` | `transferGuild` | `services/guildService.js`:29 | done | `components/guild/MemberList.test.jsx`, server `account.test.js` |
| `GET` | `/upload_guild_icon` | `uploadGuildIcon` | `services/guildService.js`:35 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `guilds.test.js` |
| `GET` | `/guilds/:guildId/members` | `fetchMembers` | `services/guildService.js`:43 | done | `components/documents/DocChannelView.test.jsx`, server `account.test.js` |
| `DELETE` | `/guilds/:guildId/members/me` | `leaveGuild` | `services/guildService.js`:47 | missing | `components/Sidebar.test.jsx`, server `blocks.test.js` |
| `DELETE` | `/guilds/:guildId/members/:userId` | `kickMember` | `services/guildService.js`:51 | done | `components/guild/MemberList.test.jsx`, server `auditLog.test.js` |
| `PUT` | `/guilds/:guildId/bans/:userId` | `banMember` | `services/guildService.js`:55 | done | `components/guild/MemberList.test.jsx`, server `auditLog.test.js` |
| `DELETE` | `/guilds/:guildId/bans/:userId` | `unbanMember` | `services/guildService.js`:59 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `auditLog.test.js` |
| `GET` | `/guilds/:guildId/bans` | `fetchBans` | `services/guildService.js`:63 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `bots.test.js` |
| `POST` | `/guilds/:guildId/invites` | `createInvite` | `services/guildService.js`:68 | done | `components/Sidebar.test.jsx`, server `account.test.js` |
| `GET` | `/guilds/:guildId/invites` | `fetchInvites` | `services/guildService.js`:72 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `account.test.js` |
| `DELETE` | `/invites/:code` | `revokeInvite` | `services/guildService.js`:76 | done | `services/guildService.test.js`, server `account.test.js` |
| `GET` | `/guilds/:guildId/vanity-url` | `fetchVanityInvite` | `services/guildService.js`:81 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `bots.test.js` |
| `PUT` | `/guilds/:guildId/vanity-url` | `setVanityInvite` | `services/guildService.js`:86 | done | `components/guild/GuildSettingsDialog.test.jsx`, server `bots.test.js` |
| `GET` | `/invites/:code` | `fetchInvite` | `services/guildService.js`:101 | missing | `services/guildService.test.js`, server `account.test.js` |
| `POST` | `/invites/:code` | `acceptInvite` | `services/guildService.js`:125 | missing | `services/guildService.test.js`, server `account.test.js` |
| `POST` | `/guilds/:guildId/categories` | `createCategory` | `services/guildService.js`:130 | done | `components/guild/CategoryPermissions.test.jsx`, server `auditLog.test.js` |
| `PATCH` | `/guilds/:guildId/categories/:categoryId` | `renameCategory` | `services/guildService.js`:134 | done | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `DELETE` | `/guilds/:guildId/categories/:categoryId` | `deleteCategory` | `services/guildService.js`:138 | missing | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `POST` | `/guilds/:guildId/channels` | `createChannel` | `services/guildService.js`:143 | done | server `auditLog.test.js` |
| `PATCH` | `/guilds/:guildId/channels/:channelId` | `updateChannel` | `services/guildService.js`:148 | done | server `auditLog.test.js` |
| `POST` | `/guilds/:guildId/channels/:channelId/clone` | `cloneChannel` | `services/guildService.js`:153 | done | `components/guild/GuildSidebar.test.jsx`, server `channelClone.test.js` |
| `DELETE` | `/guilds/:guildId/channels/:channelId` | `deleteChannel` | `services/guildService.js`:157 | missing | `components/guild/GuildSidebar.test.jsx`, server `auditLog.test.js` |
| `GET` | `/channels/:channelId/messages` | `fetchChannelMessages` | `services/guildService.js`:162 | missing | `components/documents/DocChannelView.test.jsx`, server `auditLog.test.js` |
| `POST` | `/channels/:channelId/messages` | `sendChannelMessage` | `services/guildService.js`:167 | missing | `components/documents/DocChannelView.test.jsx`, server `auditLog.test.js` |
| `PUT` | `/guild-messages/:messageId` | `editChannelMessage` | `services/guildService.js`:171 | missing | `components/documents/DocChannelView.test.jsx`, server `auditLog.test.js` |
| `DELETE` | `/guild-messages/:messageId` | `deleteChannelMessage` | `services/guildService.js`:175 | missing | `components/documents/DocChannelView.test.jsx`, server `auditLog.test.js` |
| `GET` | `/guild-messages/:messageId/edits` | `fetchMessageEditHistory` | `services/guildService.js`:181 | missing | server `editHistory.test.js` |
| `GET` | `/channels/:channelId/pins` | `fetchChannelPins` | `services/guildService.js`:185 | done | `hooks/useChannel.test.jsx`, server `pins.test.js` |
| `PUT` | `/guild-messages/:messageId/suppress-embeds` | `setChannelMessageEmbedsSuppressed` | `services/guildService.js`:195 | done | server `linkPreviews.test.js` |
| `POST` | `/guild-messages/:messageId/reactions` | `addGuildReaction` | `services/guildService.js`:199 | missing | `components/documents/DocChannelView.test.jsx`, server `bots.test.js` |
| `DELETE` | `/guild-reactions/:reactionId` | `removeGuildReaction` | `services/guildService.js`:203 | missing | `components/documents/DocChannelView.test.jsx`, server `guildLevels.test.js` |
| `POST` | `/channels/:channelId/read` | `markChannelRead` | `services/guildService.js`:208 | missing | `components/documents/DocChannelView.test.jsx`, server `channelMutes.test.js` |
| `POST` | `/channels/:channelId/read` | `markChannelReadToLatest` | `services/guildService.js`:213 | missing | `components/Sidebar.test.jsx`, server `channelMutes.test.js` |
| `PUT` | `/guilds/:guildId/channels/:channelId/move` | `moveChannel` | `services/guildService.js`:219 | done | `components/guild/GuildSidebar.test.jsx`, server `categoryPermissions.test.js` |
| `PUT` | `/guilds/:guildId/categories/:categoryId/move` | `moveCategory` | `services/guildService.js`:224 | done | `components/guild/GuildSidebar.test.jsx`, server `channelMove.test.js` |
| `GET` | `/channels/:channelId/members` | `fetchChannelMembers` | `services/guildService.js`:229 | done | `components/documents/DocChannelView.test.jsx`, server `mentions.test.js` |
| `PUT` | `/guilds/:guildId/notifications` | `setGuildNotifications` | `services/guildService.js`:234 | missing | `components/Sidebar.test.jsx`, server `channelMutes.test.js` |
| `GET` | `/channel-mutes` | `fetchChannelMutes` | `services/guildService.js`:239 | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `PUT` | `/channels/:channelId/mute` | `muteChannel` | `services/guildService.js`:244 | missing | `components/guild/GuildSidebar.test.jsx`, server `channelMutes.test.js` |
| `DELETE` | `/channels/:channelId/mute` | `unmuteChannel` | `services/guildService.js`:248 | missing | `components/guild/GuildSidebar.test.jsx`, server `channelMutes.test.js` |
| `GET` | `/category-mutes` | `fetchCategoryMutes` | `services/guildService.js`:253 | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `PUT` | `/guilds/:guildId/categories/:categoryId/mute` | `muteCategory` | `services/guildService.js`:258 | missing | `components/guild/GuildSidebar.test.jsx`, server `channelMutes.test.js` |
| `DELETE` | `/guilds/:guildId/categories/:categoryId/mute` | `unmuteCategory` | `services/guildService.js`:262 | missing | `components/guild/GuildSidebar.test.jsx`, server `channelMutes.test.js` |
| `GET` | `/guild-mutes` | `fetchGuildMutes` | `services/guildService.js`:267 | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `PUT` | `/guilds/:guildId/mute` | `muteGuild` | `services/guildService.js`:272 | missing | `components/Sidebar.test.jsx`, server `channelMutes.test.js` |
| `DELETE` | `/guilds/:guildId/mute` | `unmuteGuild` | `services/guildService.js`:276 | missing | `components/Sidebar.test.jsx`, server `channelMutes.test.js` |
| `GET` | `/channel-notifications` | `fetchChannelNotifications` | `services/guildService.js`:281 | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `PUT` | `/channels/:channelId/notifications` | `setChannelNotifications` | `services/guildService.js`:286 | missing | `components/guild/GuildSidebar.test.jsx`, server `channelMutes.test.js` |
| `GET` | `/guild-unread` | `fetchGuildUnread` | `services/guildService.js`:292 | missing | `components/Layout.test.jsx`, server `channelMutes.test.js` |
| `POST` | `/guilds/:guildId/roles` | `createRole` | `services/guildService.js`:299 | done | server `auditLog.test.js` |
| `PATCH` | `/guilds/:guildId/roles/:roleId` | `updateRole` | `services/guildService.js`:303 | done | server `auditLog.test.js` |
| `DELETE` | `/guilds/:guildId/roles/:roleId` | `deleteRole` | `services/guildService.js`:307 | done | server `auditLog.test.js` |
| `PUT` | `/guilds/:guildId/roles/order` | `reorderRoles` | `services/guildService.js`:312 | done | server `bots.test.js` |
| `PUT` | `/guilds/:guildId/members/:userId/roles` | `setMemberRoles` | `services/guildService.js`:316 | done | `components/ProfilePopover.test.jsx`, server `auditLog.test.js` |
| `GET` | `/guilds/:guildId/channels/:channelId/overrides` | `fetchChannelOverrides` | `services/guildService.js`:321 | done | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `PUT` | `/guilds/:guildId/channels/:channelId/overrides/:targetType/:targetId` | `setChannelOverride` | `services/guildService.js`:326 | done | `components/guild/CategoryPermissions.test.jsx`, server `auditLog.test.js` |
| `GET` | `/guilds/:guildId/categories/:categoryId/overrides` | `fetchCategoryOverrides` | `services/guildService.js`:331 | done | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `PUT` | `/guilds/:guildId/categories/:categoryId/overrides/:targetType/:targetId` | `setCategoryOverride` | `services/guildService.js`:336 | done | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `PUT` | `/guilds/:guildId/channels/:channelId/sync` | `syncChannelPermissions` | `services/guildService.js`:341 | done | `components/guild/CategoryPermissions.test.jsx`, server `categoryPermissions.test.js` |
| `GET` | `/emojis` | `fetchAllEmojis` | `services/guildService.js`:348 | missing | `components/Layout.test.jsx`, server `guildEmojis.test.js` |
| `GET` | `/guilds/:guildId/emojis` | `fetchGuildEmojis` | `services/guildService.js`:352 | missing | server `guildEmojis.test.js` |
| `POST` | `/guilds/:guildId/emojis` | `addGuildEmoji` | `services/guildService.js`:357 | missing | server `guildEmojis.test.js` |
| `POST` | `/guilds/:guildId/emojis/:emojiId/ready` | `addGuildEmoji` | `services/guildService.js`:360 | missing | server `guildEmojis.test.js` |
| `PATCH` | `/guilds/:guildId/emojis/:emojiId` | `renameGuildEmoji` | `services/guildService.js`:364 | missing | server `guildEmojis.test.js` |
| `DELETE` | `/guilds/:guildId/emojis/:emojiId` | `deleteGuildEmoji` | `services/guildService.js`:368 | missing | server `guildEmojis.test.js` |
| `PUT` | `/guilds-order` | `saveGuildOrder` | `services/guildService.js`:374 | missing | `components/Layout.test.jsx`, server `guildEmojis.test.js` |
| `GET` | `/guild-folders` | `fetchGuildFolders` | `services/guildService.js`:379 | missing | `components/Layout.test.jsx`, server `guildEmojis.test.js` |
| `GET` | `/channels/:channelId/webhooks` | `fetchChannelWebhooks` | `services/guildService.js`:386 | done | `components/guild/ChannelWebhooks.test.jsx`, server `auditLog.test.js` |
| `POST` | `/channels/:channelId/webhooks` | `createWebhook` | `services/guildService.js`:391 | done | `components/guild/ChannelWebhooks.test.jsx`, server `auditLog.test.js` |
| `PATCH` | `/webhooks/:webhookId` | `updateWebhook` | `services/guildService.js`:396 | done | `components/guild/ChannelWebhooks.test.jsx`, server `auditLog.test.js` |
| `DELETE` | `/webhooks/:webhookId` | `deleteWebhook` | `services/guildService.js`:400 | done | `components/guild/ChannelWebhooks.test.jsx`, server `auditLog.test.js` |
| `GET` | `/guilds/:guildId/messages/search` | `searchGuildMessages` | `services/guildService.js`:409 | done | server `guildLimits.test.js` |
| `POST` | `/guilds/:guildId/audit-log/clear` | `clearAuditLog` | `services/guildService.js`:417 | missing | server `auditLog.test.js` |
| `GET` | `/guilds/:guildId/audit-log` | `fetchAuditLog` | `services/guildService.js`:422 | missing | server `auditLog.test.js` |
| `GET` | `/channels/:channelId/tasks` | `fetchTasks` | `services/guildService.js`:430 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `POST` | `/channels/:channelId/tasks` | `createTask` | `services/guildService.js`:435 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `PATCH` | `/tasks/:taskId` | `updateTask` | `services/guildService.js`:440 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `PUT` | `/tasks/:taskId/move` | `moveTask` | `services/guildService.js`:444 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `DELETE` | `/tasks/:taskId` | `deleteTask` | `services/guildService.js`:448 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `GET` | `/channels/:channelId/task-labels` | `fetchTaskLabels` | `services/guildService.js`:452 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `POST` | `/channels/:channelId/task-labels` | `createTaskLabel` | `services/guildService.js`:457 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `PATCH` | `/task-labels/:labelId` | `updateTaskLabel` | `services/guildService.js`:462 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `DELETE` | `/task-labels/:labelId` | `deleteTaskLabel` | `services/guildService.js`:466 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `GET` | `/tasks/:taskId/comments` | `fetchTaskComments` | `services/guildService.js`:470 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `POST` | `/tasks/:taskId/comments` | `addTaskComment` | `services/guildService.js`:474 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `PATCH` | `/task-comments/:commentId` | `editTaskComment` | `services/guildService.js`:478 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `DELETE` | `/task-comments/:commentId` | `deleteTaskComment` | `services/guildService.js`:482 | missing | `components/guild/ListChannelView.test.jsx`, server `botTasks.test.js` |
| `GET` | `/channels/:channelId/documents` | `fetchDocuments` | `services/guildService.js`:489 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/channels/:channelId/documents` | `createDocument` | `services/guildService.js`:494 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `GET` | `/documents/:documentId` | `fetchDocument` | `services/guildService.js`:498 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `PATCH` | `/documents/:documentId` | `saveDocument` | `services/guildService.js`:505 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/documents/:documentId/collab` | `joinDocumentCollab` | `services/guildService.js`:513 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `POST` | `/documents/:documentId/collab/steps` | `sendDocumentSteps` | `services/guildService.js`:518 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `GET` | `/documents/:documentId/collab/steps` | `fetchDocumentSteps` | `services/guildService.js`:523 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `POST` | `/documents/:documentId/collab/presence` | `sendDocumentPresence` | `services/guildService.js`:528 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `POST` | `/documents/:documentId/collab/details` | `setDocumentDetails` | `services/guildService.js`:533 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `POST` | `/documents/:documentId/collab/leave` | `leaveDocumentCollab` | `services/guildService.js`:537 | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `DELETE` | `/documents/:documentId` | `deleteDocument` | `services/guildService.js`:541 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/documents/:documentId/reactions` | `addDocumentReaction` | `services/guildService.js`:545 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `DELETE` | `/document-reactions/:reactionId` | `removeDocumentReaction` | `services/guildService.js`:549 | missing | `components/documents/DocChannelView.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/channels/:channelId/threads` | `createThread` | `services/guildService.js`:557 | done | `components/guild/GuildView.test.jsx`, server `botDocuments.test.js` |
| `GET` | `/channels/:channelId/threads` | `fetchChannelThreads` | `services/guildService.js`:562 | done | `components/guild/GuildView.test.jsx`, server `botDocuments.test.js` |
| `GET` | `/threads/:threadId` | `fetchThread` | `services/guildService.js`:567 | done | `components/guild/GuildView.test.jsx`, server `polls.test.js` |
| `PATCH` | `/threads/:threadId` | `updateThread` | `services/guildService.js`:572 | done | server `polls.test.js` |
| `DELETE` | `/threads/:threadId` | `deleteThread` | `services/guildService.js`:576 | done | server `polls.test.js` |
| `PUT` | `/threads/:threadId/member` | `setThreadJoined` | `services/guildService.js`:580 | done | `components/guild/GuildView.test.jsx`, server `threads.test.js` |
| `DELETE` | `/threads/:threadId/member` | `setThreadJoined` | `services/guildService.js`:581 | done | `components/guild/GuildView.test.jsx`, server `threads.test.js` |
| `GET` | `/guilds/:guildId/events` | `fetchEvents` | `services/guildService.js`:589 | missing | `components/guild/GuildSidebar.test.jsx`, server `botEvents.test.js` |
| `GET` | `/guild-events/:eventId` | `fetchEvent` | `services/guildService.js`:598 | missing | `components/events/EventsDialog.test.jsx`, server `botEvents.test.js` |
| `GET` | `/guilds/:guildId/event-history` | `fetchEventHistory` | `services/guildService.js`:604 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `POST` | `/guilds/:guildId/events` | `createEvent` | `services/guildService.js`:611 | missing | `components/events/EventEditor.test.jsx`, server `botEvents.test.js` |
| `PATCH` | `/guild-events/:eventId` | `updateEvent` | `services/guildService.js`:617 | missing | `components/events/EventEditor.test.jsx`, server `botEvents.test.js` |
| `POST` | `/guild-events/:eventId/start` | `startEvent` | `services/guildService.js`:621 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `POST` | `/guild-events/:eventId/end` | `endEvent` | `services/guildService.js`:625 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `DELETE` | `/guild-events/:eventId` | `cancelEvent` | `services/guildService.js`:631 | missing | `components/events/EventsDialog.test.jsx`, server `botEvents.test.js` |
| `POST` | `/guild-events/:eventId/skip` | `skipOccurrence` | `services/guildService.js`:638 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `PUT` | `/guild-events/:eventId/occurrence` | `moveOccurrence` | `services/guildService.js`:642 | missing | `components/events/EventEditor.test.jsx`, server `guildEvents.test.js` |
| `PUT` | `/guild-events/:eventId/rsvp` | `setEventRsvp` | `services/guildService.js`:649 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `GET` | `/guild-events/:eventId/rsvps` | `fetchEventRsvps` | `services/guildService.js`:655 | missing | `components/events/EventsDialog.test.jsx`, server `guildEvents.test.js` |
| `GET` | `/guilds/:guildId/media-server` | `fetchMediaServer` | `services/guildService.js`:663 | missing | server `mediaServers.test.js` |
| `PUT` | `/guilds/:guildId/media-server` | `connectMediaServer` | `services/guildService.js`:668 | missing | server `mediaServers.test.js` |
| `DELETE` | `/guilds/:guildId/media-server` | `disconnectMediaServer` | `services/guildService.js`:672 | missing | server `mediaServers.test.js` |
| `PATCH` | `/guilds/:guildId/levels` | `updateLevelSettings` | `services/guildService.js`:676 | missing | server `guildLevels.test.js` |
| `GET` | `/guilds/:guildId/levels/members` | `fetchLeaderboard` | `services/guildService.js`:681 | missing | server `guildLevels.test.js` |
| `GET` | `/guilds/:guildId/levels/members/:userId` | `fetchMemberLevel` | `services/guildService.js`:686 | done | `components/ProfilePopover.test.jsx`, server `guildLevels.test.js` |
| `PATCH` | `/guilds/:guildId/levels/members/:userId` | `changeMemberXp` | `services/guildService.js`:691 | done | `components/ProfilePopover.test.jsx`, server `guildLevels.test.js` |
| `GET` | `/guilds/:guildId/imports` | `listImports` | `services/historyImport/importService.js`:7 | missing | server `guildImports.test.js` |
| `GET` | `/guilds/:guildId/imports/:importId` | `getImport` | `services/historyImport/importService.js`:8 | missing | server `guildImports.test.js` |
| `POST` | `/guilds/:guildId/imports` | `createImport` | `services/historyImport/importService.js`:9 | missing | server `guildImports.test.js` |
| `PUT` | `/guilds/:guildId/imports/:importId/mapping` | `setMapping` | `services/historyImport/importService.js`:10 | missing | server `guildImports.test.js` |
| `POST` | `/guilds/:guildId/imports/:importId/messages` | `addMessages` | `services/historyImport/importService.js`:11 | missing | server `guildImports.test.js` |
| `POST` | `/guilds/:guildId/imports/:importId/known` | `knownMessages` | `services/historyImport/importService.js`:12 | missing | server `guildImports.test.js` |
| `POST` | `/guilds/:guildId/imports/:importId/finish` | `finishImport` | `services/historyImport/importService.js`:13 | missing | server `guildImports.test.js` |
| `DELETE` | `/guilds/:guildId/imports/:importId` | `deleteImport` | `services/historyImport/importService.js`:14 | missing | server `guildImports.test.js` |
| `POST` | `/guilds/:guildId/imports/:importId/files` | `uploadFile` | `services/historyImport/importService.js`:19 | missing | server `guildImports.test.js` |
| `PUT` | `/guilds/:guildId/imports/:importId/authors/:authorId/avatar` | `uploadAuthorAvatar` | `services/historyImport/importService.js`:27 | missing | server `guildImports.test.js` |
| `GET` | `/guild-imports/me` | `linkedToMe` | `services/historyImport/importService.js`:34 | missing | server `guildImports.test.js` |
| `POST` | `/guild-imports/me/unlink-all` | `unlinkAll` | `services/historyImport/importService.js`:35 | missing | server `guildImports.test.js` |
| `POST` | `/guild-imports/authors/:authorId/unlink` | `unlinkImportedAuthor` | `services/historyImport/importService.js`:36 | missing | server `guildImports.test.js` |
| `POST` | `/reports` | `sendReport` | `services/reportService.js`:10 | partial | `components/ReportDialog.test.jsx`, server `adminAlerts.test.js` |
| `GET` | `/admin/reports` | `fetchReports` | `services/reportService.js`:14 | missing | server `reports.test.js` |
| `POST` | `/admin/reports/:id/dismiss` | `dismissReport` | `services/reportService.js`:18 | missing | server `adminAlerts.test.js` |
| `POST` | `/admin/reports/:id/delete-message` | `deleteReportedMessage` | `services/reportService.js`:22 | missing | server `reports.test.js` |
| `POST` | `/admin/users/:userId/suspend` | `suspendUser` | `services/reportService.js`:26 | missing | server `reports.test.js` |
| `DELETE` | `/admin/users/:userId/suspension` | `liftSuspension` | `services/reportService.js`:30 | missing | `utils/personMenu.test.js`, server `reports.test.js` |
| `PUT` | `/preferences` | `setPreference` | `utils/preferences.js`:53 | missing | `components/guild/NsfwAgeGate.test.jsx`, server `botDms.test.js` |
| `POST` | `/typing` | `post` | `services/typingService.js`:28 | missing | `services/typingService.test.js`, server `bots.test.js` |
| `POST` | `/session-cookie` | `moveLoginToCookie` | `services/loginCookie.js`:13 | missing | `AuthProvider.test.jsx`, server `sessionCookie.test.js` |
| `POST` | `/save-subscription` | `ensureSubscription` | `services/pushService.js`:101 | missing | `services/pushService.android.test.js`, server `adminAlerts.test.js` |
| `POST` | `/save-subscription` | `ensureSubscription` | `services/pushService.js`:127 | missing | `services/pushService.android.test.js`, server `adminAlerts.test.js` |
| `POST` | `/delete-subscription` | `disableNotificationsOnThisDevice` | `services/pushService.js`:171 | missing | `services/pushService.android.test.js`, server `push.test.js` |
| `POST` | `/delete-subscription` | `disableNotificationsOnThisDevice` | `services/pushService.js`:180 | missing | `services/pushService.android.test.js`, server `push.test.js` |
| `POST` | `/notifications/read` | `closeReadNotifications` | `services/pushService.js`:213 | missing | `services/pushService.test.js`, server `notificationClear.test.js` |
| `POST` | `/test-push` | `sendTestNotification` | `services/pushService.js`:223 | missing | `components/NotificationSettings.test.jsx`, server `desktopNotifications.test.js` |
| `POST` | `/socket-ticket` | `identifyWithTicket` | `utils/ws-client.js`:214 | missing | `utils/ws-client.test.js`, server `sessionCookie.test.js` |
| `PUT` | `/blocks/:userId` | `blockUser` | `utils/blocks.js`:29 | missing | `components/PageMenus.test.jsx`, server `blocks.test.js` |
| `DELETE` | `/blocks/:userId` | `unblockUser` | `utils/blocks.js`:33 | missing | `components/PageMenus.test.jsx`, server `blocks.test.js` |
| `PUT` | `/blocks/webhooks/:webhookId` | `blockWebhook` | `utils/blocks.js`:37 | done | `components/PageMenus.test.jsx`, server `blocks.test.js` |
| `DELETE` | `/blocks/webhooks/:webhookId` | `unblockWebhook` | `utils/blocks.js`:41 | missing | `components/PageMenus.test.jsx`, server `blocks.test.js` |
| `GET` | `/friends` | `loadFriends` | `utils/friends.js`:29 | done | `components/Friends.test.jsx`, server `friendPushes.test.js` |
| `PUT` | `/friends/:userId` | `addFriend` | `utils/friends.js`:41 | done | `components/Friends.test.jsx`, server `friendPushes.test.js` |
| `POST` | `/friends` | `addFriendByName` | `utils/friends.js`:42 | done | `components/Friends.test.jsx`, server `friendPushes.test.js` |
| `DELETE` | `/friends/:userId` | `removeFriend` | `utils/friends.js`:44 | done | `components/Friends.test.jsx`, server `friendPushes.test.js` |
| `GET` | `/admin/users` | `loadAdminUsers` | `utils/adminUsers.js`:19 | missing | server `reports.test.js` |
| `POST` | `/admin/admins` | `makeAdmin` | `utils/adminUsers.js`:29 | missing | server `gifs.test.js` |
| `DELETE` | `/admin/admins/:userId` | `removeAdmin` | `utils/adminUsers.js`:30 | missing | `components/AdminSettings.test.jsx`, server `adminAlerts.test.js` |
| `PUT` | `/emoji-usage` | `save` | `emoji/emojiUsage.js`:159 | missing | `emoji/emojiUsage.test.js`, server `emojiUsage.test.js` |
| `GET` | `/emoji-usage` | `load` | `emoji/emojiUsage.js`:198 | missing | `emoji/emojiUsage.test.js`, server `emojiUsage.test.js` |
| `PUT` | `/dictionary` | `save` | `spellcheck/personalDictionary.js`:99 | missing | `components/Attachment.test.jsx`, server `dictionary.test.js` |
| `GET` | `/dictionary` | `load` | `spellcheck/personalDictionary.js`:126 | missing | `components/Attachment.test.jsx`, server `dictionary.test.js` |
| `GET` | `/gifs/trending` | `trendingGifs` | `services/gifService.js`:8 | partial | `components/GifPicker.test.jsx`, server `gifs.test.js` |
| `GET` | `/gifs/search` | `searchGifs` | `services/gifService.js`:13 | partial | `components/GifPicker.test.jsx`, server `gifs.test.js` |
| `GET` | `/gif-favorites` | `getGifFavorites` | `services/gifService.js`:19 | partial | `components/GifPicker.test.jsx`, server `gifs.test.js` |
| `PUT` | `/gif-favorites/:gifId` | `addGifFavorite` | `services/gifService.js`:24 | partial | `components/GifPicker.test.jsx`, server `gifs.test.js` |
| `DELETE` | `/gif-favorites/:id` | `removeGifFavorite` | `services/gifService.js`:28 | partial | `components/GifPicker.test.jsx`, server `gifs.test.js` |
| `POST` | `/profile/:kind` | `uploadProfilePicture` | `services/profileService.js`:19 | missing | `components/UserProfile.test.jsx`, server `avatars.test.js` |
| `POST` | `/profile/:kind/:uploadId/ready` | `uploadProfilePicture` | `services/profileService.js`:28 | missing | `components/UserProfile.test.jsx`, server `avatars.test.js` |
| `DELETE` | `/profile/banner` | `removeBanner` | `services/profileService.js`:33 | missing | `components/UserProfile.test.jsx`, server `avatars.test.js` |
| `GET` | `/users/:userId/profile` | `fetchUserProfile` | `services/profileService.js`:38 | missing | `components/UserProfile.test.jsx`, server `userProfiles.test.js` |
| `DELETE` | `/profile/avatar` | `removeProfilePicture` | `services/profileService.js`:43 | missing | `components/UserProfile.test.jsx`, server `avatars.test.js` |
| `PUT` | `/profile` | `updateProfile` | `services/profileService.js`:50 | missing | `AuthProvider.test.jsx`, server `account.test.js` |
| `GET` | `/config` | `ConnectionStrip` | `components/ConnectionStrip.jsx`:42 | missing | `components/ErrorState.test.jsx`, server `dm.test.js` |
| `GET` | `/config` | `tryNow` | `components/ConnectionStrip.jsx`:52 | missing | server `dm.test.js` |
| `GET` | `/inbox` | `useInbox` | `hooks/useInbox.js`:15 | missing | `components/DesktopTitleBar.test.jsx`, server `inbox.test.js` |
| `POST` | `/logout` | `endOnServer` | `services/logout.js`:50 | missing | `services/logout.test.js`, server `sessionCookie.test.js` |
| `GET` | `/profile` | `PendingApproval` | `components/PendingApproval.jsx`:30 | missing | `components/PendingApproval.test.jsx`, server `account.test.js` |
| `POST` | `/terms/accept` | `accept` | `components/TermsGate.jsx`:20 | missing | `components/TermsGate.test.jsx`, server `terms.test.js` |
| `GET` | `/profile` | `fetchProfile` | `AuthProvider.jsx`:43 | missing | `AuthProvider.test.jsx`, server `account.test.js` |
| `GET` | `/profile` | `lookForServer` | `AuthProvider.jsx`:83 | missing | `AuthProvider.test.jsx`, server `account.test.js` |
| `GET` | `/link-rules` | `refreshLinkRules` | `services/linkRules.js`:52 | done | `services/linkRules.test.js`, server `linkRules.test.js` |
| `GET` | `/recent-chats` | `fetchRecentChats` | `services/shareService.js`:32 | missing | `components/ShareDialog.test.jsx`, server `recentChats.test.js` |
| `GET` | `/channels/:channelId/commands` | `fetchCommands` | `services/interactionService.js`:11 | done | `components/CommandComposer.test.jsx`, server `interactions.test.js` |
| `POST` | `/channels/:channelId/command-interactions` | `runCommand` | `services/interactionService.js`:20 | done | `components/CommandComposer.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/channels/:channelId/command-interactions` | `runCommand` | `services/interactionService.js`:24 | done | `components/CommandComposer.test.jsx`, server `botDocuments.test.js` |
| `POST` | `/channels/:channelId/autocomplete` | `autocomplete` | `services/interactionService.js`:29 | done | `components/CommandComposer.test.jsx`, server `guildLimits.test.js` |
| `POST` | `/guild-messages/:messageId/component-interactions` | `useComponent` | `services/interactionService.js`:34 | done | `components/InteractionNotes.test.jsx`, server `interactions.test.js` |
| `POST` | `/modals/:modalId` | `submitModal` | `services/interactionService.js`:39 | done | `components/BotModal.test.jsx`, server `interactions.test.js` |
| `DELETE` | `/ephemeral-messages/:messageId` | `dismissEphemeral` | `services/interactionService.js`:44 | done | `components/InteractionNotes.test.jsx` |
| `POST` | `/polls/:kind/:messageId/timer` | `registerPollTimer` | `services/pollService.js`:8 | partial | server `groupDms.test.js` |
| `POST` | `/polls/:kind/:messageId/end` | `endPollOnServer` | `services/pollService.js`:14 | partial | server `chatLimits.test.js` |
| `GET` | `/guild-messages/:messageId/reactions` | `fetchGuildPollReactions` | `services/pollService.js`:21 | done | `hooks/useChannel.test.jsx`, server `bots.test.js` |
| `DELETE` | `/guild-messages/:messageId/poll-answers/:answerId` | `removeGuildPollAnswer` | `services/pollService.js`:29 | missing | server `polls.test.js` |
| `GET` | `/guilds/:guildId/soundboard` | `loadSoundboard` | `voice/soundboard.js`:146 | done | server `soundboard.test.js` |
| `POST` | `/guilds/:guildId/channels/:channelId/soundboard/:soundId` | `playSoundboardSound` | `voice/soundboard.js`:186 | done | server `soundboard.test.js` |
| `GET` | `/soundboard/join-sound` | `loadJoinSound` | `voice/soundboard.js`:196 | partial (the boards; not one's own) | `voice/soundboard.test.js`, server `soundboard.test.js` |
| `PUT` | `/soundboard/join-sound` | `setJoinSound` | `voice/soundboard.js`:225 | missing | `voice/soundboard.test.js`, server `soundboard.test.js` |
| `POST` | `/guilds/:guildId/soundboard` | `addSound` | `voice/soundboard.js`:236 | missing | server `soundboard.test.js` |
| `POST` | `/guilds/:guildId/soundboard/:soundId/ready` | `addSound` | `voice/soundboard.js`:239 | missing | server `soundboard.test.js` |
| `PATCH` | `/guilds/:guildId/soundboard/:soundId` | `updateSound` | `voice/soundboard.js`:244 | missing | server `soundboard.test.js` |
| `DELETE` | `/guilds/:guildId/soundboard/:soundId` | `deleteSound` | `voice/soundboard.js`:248 | missing | server `soundboard.test.js` |
| `GET` | `/guilds/:guildId/channels/:channelId/watch-party` | `loadWatchParty` | `voice/watchParty.js`:122 | done | `voice/watchParty.test.js`, server `mediaServers.test.js` |
| `GET` | `/guilds/:guildId/channels/:channelId/watch-party/search` | `searchVideos` | `voice/watchParty.js`:170 | done | `components/voice/WatchPartyPanel.test.jsx` |
| `POST` | `/guilds/:guildId/channels/:channelId/watch-party/queue` | `addVideo` | `voice/watchParty.js`:175 | done | `components/voice/WatchPartyPanel.test.jsx` |
| `GET` | `/guilds/:guildId/channels/:channelId/watch-party/media-search` | `searchMedia` | `voice/watchParty.js`:181 | done | `components/voice/WatchPartyPanel.test.jsx` |
| `GET` | `/guilds/:guildId/channels/:channelId/watch-party/media-episodes/:seriesId` | `mediaEpisodes` | `voice/watchParty.js`:186 | done | `components/voice/WatchPartyPanel.test.jsx` |
| `POST` | `/guilds/:guildId/channels/:channelId/watch-party/queue` | `addMedia` | `voice/watchParty.js`:191 | done | `components/voice/WatchPartyPanel.test.jsx` |
| `GET` | `/guilds/:guildId/channels/:channelId/watch-party/stream/:itemId` | `streamOf` | `voice/watchParty.js`:195 | done | `components/Activities.test.jsx` |
| `DELETE` | `/guilds/:guildId/channels/:channelId/watch-party/queue/:itemId` | `removeVideo` | `voice/watchParty.js`:217 | done | by hand (browser's network panel) |
| `PUT` | `/guilds/:guildId/channels/:channelId/watch-party/queue/:itemId/move` | `moveVideo` | `voice/watchParty.js`:220 | done | by hand (browser's network panel) |
| `PUT` | `/guilds/:guildId/channels/:channelId/watch-party/playback` | `setPlayback` | `voice/watchParty.js`:224 | done | by hand (browser's network panel) |
| `POST` | `/guilds/:guildId/channels/:channelId/watch-party/skip` | `skipVideo` | `voice/watchParty.js`:227 | done | `voice/watchParty.test.js` |
| `PUT` | `/guilds/:guildId/channels/:channelId/watch-party/duration` | `reportDuration` | `voice/watchParty.js`:234 | done | `voice/watchParty.test.js` |
| `GET` | `/bot-dms` | `fetchBotDms` | `services/botDmService.js`:7 | done | `components/Layout.test.jsx`, server `botDms.test.js` |
| `POST` | `/bot-dms` | `startBotDm` | `services/botDmService.js`:9 | partial | server `botDms.test.js` |
| `GET` | `/bot-dms/:dmId/messages` | `fetchBotDmMessages` | `services/botDmService.js`:10 | done | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `POST` | `/bot-dms/:dmId/messages` | `sendBotDmMessage` | `services/botDmService.js`:11 | done | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `PUT` | `/bot-dms/:dmId/messages/:messageId` | `editBotDmMessage` | `services/botDmService.js`:12 | done | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `DELETE` | `/bot-dms/:dmId/messages/:messageId` | `deleteBotDmMessage` | `services/botDmService.js`:13 | partial | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `POST` | `/bot-dms/:dmId/read` | `markBotDmRead` | `services/botDmService.js`:16 | partial | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `DELETE` | `/bot-dms/:dmId` | `deleteBotDm` | `services/botDmService.js`:18 | done | `components/BotDm.test.jsx`, server `botDms.test.js` |
| `GET` | `/admin/alerts` | `load` | `hooks/useAdminAlerts.js`:17 | missing | `components/Attachment.test.jsx`, server `adminAlerts.test.js` |
| `GET` | `/preferences` | `load` | `hooks/usePreferencesSync.js`:12 | missing | `components/Attachment.test.jsx`, server `botDms.test.js` |
| `GET` | `/blocks` | `load` | `hooks/useBlocksSync.js`:11 | missing | `components/Attachment.test.jsx`, server `blocks.test.js` |
| `GET` | `/admin` | `useIsAdmin` | `hooks/useIsAdmin.js`:10 | missing | `components/AdminSettings.test.jsx`, server `gifs.test.js` |
| `GET` | `/applications` | `fetchApplications` | `services/developerService.js`:19 | missing | `components/developers/DeveloperPortal.test.jsx`, server `account.test.js` |
| `GET` | `/applications/:id` | `fetchApplication` | `services/developerService.js`:20 | missing | `components/developers/DeveloperPortal.test.jsx`, server `avatars.test.js` |
| `POST` | `/applications` | `createApplication` | `services/developerService.js`:22 | missing | `components/developers/DeveloperPortal.test.jsx`, server `account.test.js` |
| `PATCH` | `/applications/:id` | `updateApplication` | `services/developerService.js`:24 | missing | `components/developers/DeveloperPortal.test.jsx`, server `avatars.test.js` |
| `DELETE` | `/applications/:id` | `deleteApplication` | `services/developerService.js`:25 | missing | `components/developers/DeveloperPortal.test.jsx`, server `avatars.test.js` |
| `POST` | `/applications/:id/token` | `resetToken` | `services/developerService.js`:27 | missing | `components/developers/DeveloperPortal.test.jsx`, server `bots.test.js` |
| `DELETE` | `/applications/:id/guilds/:guildId` | `removeFromGuild` | `services/developerService.js`:28 | missing | `components/developers/DeveloperPortal.test.jsx` |
| `POST` | `/applications/:id/client-secret` | `resetClientSecret` | `services/developerService.js`:30 | missing | server `oauth.test.js` |
| `GET` | `/oauth2/authorize` | `fetchLogin` | `services/developerService.js`:33 | missing | `components/developers/AuthorizePage.test.jsx`, server `botDms.test.js` |
| `POST` | `/oauth2/authorize` | `answerLogin` | `services/developerService.js`:35 | missing | `components/developers/AuthorizePage.test.jsx`, server `botDms.test.js` |
| `GET` | `/oauth2/authorised-apps` | `fetchAuthorisedApps` | `services/developerService.js`:38 | missing | server `oauth.test.js` |
| `DELETE` | `/oauth2/authorised-apps/:id` | `removeAuthorisedApp` | `services/developerService.js`:39 | missing | server `oauth.test.js` |
| `GET` | `/oauth2/authorize` | `fetchAuthorization` | `services/developerService.js`:48 | missing | `components/developers/AuthorizePage.test.jsx`, server `botDms.test.js` |
| `POST` | `/oauth2/authorize` | `authorize` | `services/developerService.js`:51 | missing | `components/developers/AuthorizePage.test.jsx`, server `botDms.test.js` |
| `PATCH` | `/admin/voice-regions/:regionId` | `save` | `components/VoiceRegionsAdmin.jsx`:84 | missing | `components/Attachment.test.jsx`, server `voiceRegions.test.js` |
| `POST` | `/admin/voice-regions` | `save` | `components/VoiceRegionsAdmin.jsx`:85 | missing | `components/Attachment.test.jsx`, server `voiceRegions.test.js` |
| `DELETE` | `/admin/voice-regions/:regionId` | `VoiceRegionsAdmin` | `components/VoiceRegionsAdmin.jsx`:182 | missing | server `voiceRegions.test.js` |
| `PATCH` | `/admin/voice-regions/:regionId` | `VoiceRegionsAdmin` | `components/VoiceRegionsAdmin.jsx`:189 | missing | server `voiceRegions.test.js` |
| `GET` | `/admin/storage` | `StorageAdmin` | `components/StorageAdmin.jsx`:39 | missing | `components/StorageAdmin.test.jsx` |
| `PUT` | `/admin/settings/:setting.key` | `save` | `components/AdminSettings.jsx`:49 | missing | `components/Attachment.test.jsx` |
| `PUT` | `/admin/settings/:setting.key` | `save` | `components/AdminSettings.jsx`:105 | missing | `components/Attachment.test.jsx` |
| `POST` | `/admin/admins` | `add` | `components/AdminSettings.jsx`:170 | missing | `components/AdminSettings.test.jsx`, server `gifs.test.js` |
| `DELETE` | `/admin/admins/:id` | `remove` | `components/AdminSettings.jsx`:181 | missing | `components/AdminSettings.test.jsx`, server `adminAlerts.test.js` |
| `POST` | `/admin/requests/:id/approve` | `act` | `components/AdminSettings.jsx`:234 | missing | `components/AdminSettings.test.jsx`, server `adminAlerts.test.js` |
| `DELETE` | `/admin/requests/:id` | `act` | `components/AdminSettings.jsx`:235 | missing | `components/AdminSettings.test.jsx`, server `signups.test.js` |
| `GET` | `/admin/requests/history` or `/admin/tester-requests/history` | `RequestHistory` | `components/AdminSettings.jsx`:318 | missing | by hand (browser's network panel) |
| `GET` | `/admin/requests/history` or `/admin/tester-requests/history` | `loadMore` | `components/AdminSettings.jsx`:333 | missing | by hand (browser's network panel) |
| `DELETE` | `/admin/requests/history` or `/admin/tester-requests/history/:id` | `forget` | `components/AdminSettings.jsx`:347 | missing | `services/pushService.android.test.js` |
| `POST` | `/admin/invites` | `create` | `components/AdminSettings.jsx`:396 | missing | `components/AdminSettings.test.jsx`, server `signups.test.js` |
| `DELETE` | `/admin/invites/:code` | `revoke` | `components/AdminSettings.jsx`:407 | missing | `components/AdminSettings.test.jsx`, server `signups.test.js` |
| `GET` | `/admin/tester-requests` | `load` | `components/AdminSettings.jsx`:489 | missing | `components/AdminSettings.test.jsx`, server `testerRequests.test.js` |
| `DELETE` | `/admin/tester-requests/:id` | `act` | `components/AdminSettings.jsx`:508 | missing | `components/AdminSettings.test.jsx`, server `adminAlerts.test.js` |
| `PUT` | `/admin/tester-requests/:id` | `act` | `components/AdminSettings.jsx`:509 | missing | `components/AdminSettings.test.jsx`, server `adminAlerts.test.js` |
| `GET` | `/admin` | `load` | `components/AdminSettings.jsx`:604 | missing | `components/AdminSettings.test.jsx`, server `gifs.test.js` |
| `GET` | `/profile` | `Layout` | `components/Layout.jsx`:238 | missing | `components/Layout.test.jsx`, server `account.test.js` |
| `GET` | `/dm-get-unread` | `fetchUnreadMessages` | `components/Layout.jsx`:274 | missing | `components/Layout.test.jsx`, server `calls.test.js` |
| `GET` | `/config` | `fetchConfig` | `App.jsx`:114 | missing | server `dm.test.js` |

### Requests that don't go through the API client

| Request | React source | Status | Verify |
|---|---|---|---|
| Upload straight to the object store, with progress | `services/attachmentUpload.js` | done | `services/attachmentUpload.test.js`, `node e2e/largeuploads.mjs` |
| Guild icons, emoji, sounds, profile pictures: the original to the object store | `services/profileService.js` | missing | `node e2e/userprofile.mjs` |
| Encrypted attachments, whole or by range | `services/attachmentCache.js` | partial | `services/attachmentCache.test.js` |
| `POST /update-subscription`, from the service worker without a login | `service-worker.js` | missing | by hand: a browser that replaces its push subscription |
| `GET /config` on a server being chosen | `utils/server.js` | missing | `node e2e/servers.mjs` |
| The app's sounds, soundboard sounds | `sounds/sounds.js` | missing | `sounds/sounds.test.js` |
| Spelling dictionaries, from the app itself | `spellcheck/spellWorker.js` | missing | `node e2e/textmenu.mjs` |
| A webhook's file, to save it | `components/MessageFiles.jsx` | partial | `node e2e/webhooks.mjs` |

## Websocket messages

| Message | Direction | Handled in | Status | Verify |
|---|---|---|---|---|
| `presence` | sent | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `activities.test.js` |
| `activity` | sent | `utils/ws-client.js` | missing | server `activities.test.js` |
| `ping` | sent | `utils/ws-client.js` | missing | `components/DesktopTitleBar.test.jsx`, `components/InteractionNotes.test.jsx`, server `botDms.test.js` |
| `identify` | sent | `utils/ws-client.js` | missing | `components/developers/AuthorizePage.test.jsx`, `utils/ws-client.test.js`, server `activities.test.js` |
| `account_approved` | received | `utils/ws-client.js` | missing | server `signups.test.js` |
| `account_deleted` | received | `utils/ws-client.js` | missing | server `account.test.js` |
| `account_suspended` | received | `utils/ws-client.js` | missing | server `reports.test.js` |
| `admin_alerts` | received | `utils/ws-client.js` | missing | server `adminAlerts.test.js` |
| `blocks` | received | `utils/ws-client.js` | missing | server `blocks.test.js` |
| `conversation_settings` | received | `utils/ws-client.js` | missing | server `conversationSettings.test.js` |
| `delete_dm` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `notes.test.js` |
| `dictionary` | received | `utils/ws-client.js` | missing | server `dictionary.test.js` |
| `dm_link_previews` | received | `utils/ws-client.js` | missing | by hand, two browsers open |
| `dm_pin` | received | `utils/ws-client.js` | missing | server `pins.test.js` |
| `dm_read` | received | `utils/ws-client.js` | missing | `components/Layout.test.jsx`, server `notificationClear.test.js` |
| `edit_dm` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `notes.test.js` |
| `emoji_usage` | received | `utils/ws-client.js` | missing | server `emojiUsage.test.js` |
| `friends` | received | `utils/ws-client.js` | done | server `friends.test.js` |
| `message_sound` | received | `utils/ws-client.js` | missing | server `desktopNotifications.test.js` |
| `new_dm` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `calls.test.js` |
| `notification` | received | `utils/ws-client.js` | missing | server `desktopNotifications.test.js` |
| `notification_clear` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `calls.test.js` |
| `pong` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `presence.test.js` |
| `preferences` | received | `utils/ws-client.js` | missing | server `preferences.test.js` |
| `presence_snapshot` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `activities.test.js` |
| `reaction_add` | received | `utils/ws-client.js` | missing | by hand, two browsers open |
| `reaction_remove` | received | `utils/ws-client.js` | missing | by hand, two browsers open |
| `reports_changed` | received | `utils/ws-client.js` | missing | server `reports.test.js` |
| `session_revoked` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `sessions.test.js` |
| `signup_requests` | received | `utils/ws-client.js` | missing | by hand, two browsers open |
| `tester_requests` | received | `utils/ws-client.js` | missing | server `testerRequests.test.js` |
| `typing` | received | `utils/ws-client.js` | missing | server `typing.test.js` |
| `user_activities` | received | `utils/ws-client.js` | missing | server `activities.test.js` |
| `user_profile` | received | `utils/ws-client.js` | missing | server `account.test.js` |
| `user_status` | received | `utils/ws-client.js` | missing | `utils/ws-client.test.js`, server `presence.test.js` |
| `bot_dm_delete` | received | `services/floatingVideo.js`, `hooks/useBotDmList.js` | done | `services/floatingVideo.test.js` |
| `bot_dm_message_delete` | received | `services/floatingVideo.js`, `hooks/useBotDm.js` | done | by hand, two browsers open |
| `bot_dm_message_edit` | received | `hooks/useBotDm.js` | done | by hand, two browsers open |
| `bot_dm_message_new` | received | `hooks/useBotDmList.js`, `hooks/useBotDm.js` | done | `components/BotDm.test.jsx`, `hooks/loadingRace.test.jsx` |
| `bot_dm_read` | received | `hooks/useBotDmList.js` | partial | by hand, two browsers open |
| `call_end` | received | `voice/callClient.js` | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `call_incoming` | received | `voice/callClient.js` | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `call_update` | received | `voice/callClient.js` | partial | `voice/callClient.test.js`, server `calls.test.js` |
| `group_dm_add` | received | `hooks/useGroupList.js` | missing | server `groupDms.test.js` |
| `group_dm_epoch` | received | `hooks/useGroupList.js`, `hooks/useGroupConversation.js` | missing | by hand, two browsers open |
| `group_dm_message_delete` | received | `services/floatingVideo.js`, `hooks/useGroupConversation.js` | missing | `services/floatingVideo.test.js`, server `groupDms.test.js` |
| `group_dm_message_edit` | received | `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_message_link_previews` | received | `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_message_new` | received | `hooks/useGroupList.js`, `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_message_pin` | received | `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_reaction_add` | received | `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_reaction_remove` | received | `hooks/useGroupConversation.js` | missing | server `groupDms.test.js` |
| `group_dm_read` | received | `hooks/useGroupList.js` | missing | `hooks/useGroupList.test.js` |
| `group_dm_remove` | received | `hooks/useGroupList.js` | missing | server `groupDms.test.js` |
| `group_dm_update` | received | `voice/callClient.js`, `hooks/useGroupList.js`, `hooks/useGroupConversation.js` | missing | `voice/callClient.test.js`, server `account.test.js` |
| `guild_add` | received | `voice/soundboard.js`, `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `guilds.test.js` |
| `guild_category_mute` | received | `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `guild_channel_mute` | received | `hooks/useGuildList.js` | missing | server `channelMutes.test.js` |
| `guild_channel_notify` | received | `hooks/useGuildList.js` | missing | server `channelMutes.test.js` |
| `guild_channel_read` | received | `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `notificationClear.test.js` |
| `guild_document_collab_end` | received | `documents/documentCollab.js` | missing | server `documentCollab.test.js` |
| `guild_document_delete` | received | `hooks/useDocuments.js` | missing | `components/documents/DocChannelView.test.jsx`, server `guildDocuments.test.js` |
| `guild_document_details` | received | `documents/documentCollab.js` | missing | `components/documents/DocChannelView.test.jsx` |
| `guild_document_presence` | received | `documents/documentCollab.js` | missing | `documents/documentCollab.test.js`, server `documentCollab.test.js` |
| `guild_document_reaction_add` | received | `hooks/useDocuments.js` | missing | `components/documents/DocChannelView.test.jsx`, server `guildDocuments.test.js` |
| `guild_document_reaction_remove` | received | `hooks/useDocuments.js` | missing | server `guildDocuments.test.js` |
| `guild_document_saved` | received | `documents/documentCollab.js` | missing | server `documentCollab.test.js` |
| `guild_document_steps` | received | `documents/documentCollab.js` | missing | `components/documents/DocChannelView.test.jsx`, `documents/documentCollab.test.js`, server `documentCollab.test.js` |
| `guild_document_update` | received | `hooks/useDocuments.js` | missing | server `documentCollab.test.js` |
| `guild_document_upsert` | received | `hooks/useDocuments.js` | missing | `components/documents/DocChannelView.test.jsx`, server `documentCollab.test.js` |
| `guild_emojis_update` | received | `hooks/useGuildList.js` | missing | server `guildEmojis.test.js` |
| `guild_ephemeral_delete` | received | `hooks/useChannel.js` | done | `hooks/useChannel.test.jsx` |
| `guild_ephemeral_edit` | received | `hooks/useChannel.js` | done | `hooks/useChannel.test.jsx`, server `interactions.test.js` |
| `guild_ephemeral_message` | received | `hooks/useChannel.js` | done | `hooks/useChannel.test.jsx`, server `interactions.test.js` |
| `guild_event_create` | received | `hooks/useGuildEvents.js` | missing | server `guildEvents.test.js` |
| `guild_event_delete` | received | `hooks/useGuildEvents.js`, `components/events/EventEmbed.jsx` | missing | server `guildEvents.test.js` |
| `guild_event_interest` | received | `hooks/useGuildEvents.js`, `components/events/EventEmbed.jsx` | missing | server `guildEvents.test.js` |
| `guild_event_update` | received | `hooks/useGuildEvents.js`, `components/events/EventEmbed.jsx` | missing | server `guildEvents.test.js` |
| `guild_history_changed` | received | `hooks/useChannel.js` | missing | server `guildImports.test.js` |
| `guild_join_sound` | received | `voice/soundboard.js` | missing | `voice/soundboard.test.js`, server `soundboard.test.js` |
| `guild_member_add` | received | `components/guild/GuildView.jsx` | missing | server `guilds.test.js` |
| `guild_member_remove` | received | `components/guild/GuildView.jsx` | missing | server `account.test.js` |
| `guild_member_update` | received | `components/guild/GuildView.jsx` | missing | `components/guild/GuildView.test.jsx`, server `guildRoles.test.js` |
| `guild_member_xp` | received | `components/guild/GuildView.jsx` | done | server `guildLevels.test.js` |
| `guild_mention` | received | `hooks/useGuildList.js` | missing | server `mentions.test.js` |
| `guild_message_delete` | received | `services/floatingVideo.js`, `hooks/useChannel.js`, `hooks/useDocuments.js` | missing | `components/guild/GuildView.test.jsx`, `services/floatingVideo.test.js`, server `threads.test.js` |
| `guild_message_edit` | received | `hooks/useChannel.js` | missing | `components/guild/GuildView.test.jsx`, `hooks/useChannel.test.jsx`, server `guilds.test.js` |
| `guild_message_embeds` | received | `hooks/useChannel.js` | done | server `linkPreviews.test.js` |
| `guild_message_new` | received | `hooks/useGuildList.js`, `hooks/useChannel.js`, `hooks/useDocuments.js` | missing | `components/documents/DocChannelView.test.jsx`, `components/guild/GuildView.test.jsx`, server `guildDocuments.test.js` |
| `guild_message_pin` | received | `hooks/useChannel.js` | missing | server `pins.test.js` |
| `guild_mute` | received | `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `channelMutes.test.js` |
| `guild_order` | received | `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `guildEmojis.test.js` |
| `guild_poll_voters` | received | `hooks/useChannel.js` | done | `hooks/useChannel.test.jsx`, server `polls.test.js` |
| `guild_reaction_add` | received | `hooks/useChannel.js` | missing | `components/guild/GuildView.test.jsx`, server `guilds.test.js` |
| `guild_reaction_remove` | received | `hooks/useChannel.js` | missing | `components/guild/GuildView.test.jsx`, server `polls.test.js` |
| `guild_remove` | received | `voice/soundboard.js`, `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `account.test.js` |
| `guild_soundboard_play` | received | `voice/soundboard.js` | done | `voice/soundboard.test.js`, server `soundboard.test.js` |
| `guild_soundboard_update` | received | `voice/soundboard.js` | done | server `soundboard.test.js` |
| `guild_task_comment_delete` | received | `components/guild/TaskDetail.jsx`, `hooks/useTaskBoard.js` | missing | server `guildTasks.test.js` |
| `guild_task_comment_edit` | received | `components/guild/TaskDetail.jsx` | missing | by hand, two browsers open |
| `guild_task_comment_new` | received | `components/guild/TaskDetail.jsx`, `hooks/useTaskBoard.js` | missing | server `guildTasks.test.js` |
| `guild_task_delete` | received | `hooks/useTaskBoard.js` | missing | `components/guild/ListChannelView.test.jsx`, server `guildTasks.test.js` |
| `guild_task_label_delete` | received | `hooks/useTaskBoard.js` | missing | `components/guild/ListChannelView.test.jsx`, server `guildTasks.test.js` |
| `guild_task_label_upsert` | received | `hooks/useTaskBoard.js` | missing | `components/guild/ListChannelView.test.jsx`, server `guildTasks.test.js` |
| `guild_task_upsert` | received | `hooks/useTaskBoard.js` | missing | `components/guild/ListChannelView.test.jsx`, server `guildTasks.test.js` |
| `guild_tasks_move` | received | `hooks/useTaskBoard.js` | missing | `components/guild/ListChannelView.test.jsx`, server `guildTasks.test.js` |
| `guild_thread_delete` | received | `services/floatingVideo.js`, `hooks/useGuildList.js`, `hooks/useChannel.js`, `components/guild/ThreadPane.jsx`, `components/guild/ThreadList.jsx` | partial | `services/floatingVideo.test.js`, server `threads.test.js` |
| `guild_thread_member` | received | `hooks/useGuildList.js`, `components/guild/ThreadPane.jsx` | done | `components/guild/GuildView.test.jsx` |
| `guild_thread_update` | received | `hooks/useGuildList.js`, `hooks/useChannel.js`, `components/guild/ThreadPane.jsx`, `components/guild/ThreadList.jsx` | done | `components/guild/GuildView.test.jsx`, server `threads.test.js` |
| `guild_update` | received | `hooks/useGuildEvents.js`, `hooks/useGuildList.js` | missing | `components/guild/GuildView.test.jsx`, `hooks/useGuildList.test.js`, server `auditLog.test.js` |
| `guild_voice_channel` | received | `voice/voiceClient.js` | done | `voice/voiceClient.test.js`, server `voiceRegions.test.js` |
| `guild_voice_move` | received | `voice/voiceClient.js` | done | `voice/voiceClient.test.js`, server `voice.test.js` |
| `guild_voice_state` | received | `hooks/useGuildList.js` | missing | `hooks/useGuildList.test.js`, server `voice.test.js` |
| `guild_watch_party` | received | `voice/watchParty.js`, `hooks/useGuildList.js` | done | `voice/watchParty.test.js`, server `watchParty.test.js` |

## What's kept, and where

“After logging out” is whether it stays on the device.

| Where | Key | What | After logging out | React source | Status | Verify |
|---|---|---|---|---|---|---|
| localStorage | `login, token` | The saved login (`token` only where there is no cookie) | no | `utils/loginToken.js` | missing | `utils/loginToken.test.js` |
| cookie | `(HttpOnly login cookie)` | The login itself on the built-in server; the page can't read it | no | `services/loginCookie.js` | missing | by hand: change it, reload |
| localStorage | `server` | Which server to use | yes | `utils/server.js` | missing | `utils/server.test.js` |
| localStorage | `lastChat` | The chat reopened at `/` | no | `utils/lastChat.js` | done | `utils/lastChat.test.js` |
| localStorage | `lastDm` | Where the Direct Messages button goes | no | `utils/lastChat.js` | done | `utils/lastChat.test.js` |
| localStorage | `privacy` | Settings → Privacy on this device | yes | `utils/privacy.js` | missing | by hand: change it, reload |
| localStorage | `linkRules` | The downloaded tracking rules (cleaning itself is in Rust) | yes | `services/linkRules.js` | done | `services/linkRules.test.js` |
| localStorage | `theme` | Theme | yes | `utils/theme.js` | missing | `utils/theme.test.js` |
| localStorage | `seasonalTheme` | The seasonal theme on show | yes | `utils/theme.js` | missing | `utils/theme.test.js` |
| localStorage | `seasonalThemesOff` | Seasonal themes turned off | yes | `utils/theme.js` | missing | `utils/theme.test.js` |
| localStorage | `dateFormat` | Date and time format (Rust reads it through JS) | yes | `utils/dateFormat.js` | missing | `utils/dateFormat.test.js` |
| localStorage | `voicaw-language` | Language (Rust's text comes through JS) | yes | `i18n/core.js` | missing | by hand: change it, reload |
| localStorage | `messageDisplay` | Cozy or compact | yes | `utils/messageDisplay.js` | missing | `utils/messageDisplay.test.js` |
| localStorage | `messageDoubleClick` | What a double click does | yes | `utils/messageDoubleClick.js` | missing | `utils/messageDoubleClick.test.js` |
| localStorage | `spellcheck, spellcheckLanguage` | Spellcheck on or off, and its language | yes | `utils/spellcheck.js` | missing | `utils/spellcheck.test.js` |
| localStorage | `soundPrefs` | Volume and which sounds play | yes | `sounds/sounds.js` | missing | `sounds/sounds.test.js` |
| localStorage | `pipPrefs` | Corner video settings | yes | `utils/pipPrefs.js` | missing | by hand: change it, reload |
| localStorage | `pipCorner` | Which corner the players sit in | yes | `hooks/useCornerDrag.js` | missing | `hooks/useCornerDrag.test.jsx` |
| localStorage | `sidebarWidth` | The left column's width | yes | `utils/sidebarWidth.js` | done | `utils/sidebarWidth.test.js` |
| localStorage | `keyboardHeight` | The phone keyboard's last height | yes | `utils/keyboardHeight.js` | missing | `utils/keyboardHeight.test.js` |
| localStorage | `videoPrefs` | Video volume | yes | `utils/videoPlayer.js` | missing | `utils/videoPlayer.test.js` |
| localStorage | `watchPartyVolume` | Watch Together volume | yes | `components/voice/WatchPartyPlayer.jsx` | done | by hand: change it, reload |
| localStorage | `audioSettings` | Microphone, speakers, processing, push to talk | yes | `voice/audioSettings.js` | partial (`Settings::voice`; not in Settings yet) | `voice/audioSettings.test.js` |
| localStorage | `videoSettings` | Which camera | yes | `voice/videoSettings.js` | missing | `voice/videoSettings.test.js` |
| localStorage | `voicePrefs` | Muted, deafened | yes | `voice/voiceClient.js` | partial | `voice/voiceClient.test.js` |
| localStorage | `streamSettings` | Screen share quality | yes | `voice/streamSettings.js` | missing | `voice/streamSettings.test.js` |
| localStorage | `streamViewQuality` | Quality when watching | yes | `voice/streamViewSettings.js` | missing | `voice/streamViewSettings.test.js` |
| localStorage | `(per person, and per person's stream)` | How loud each person is | yes | `voice/userVolumes.js` | missing | `voice/userVolumes.test.js` |
| localStorage | `answeredCalls` | Calls already dealt with | yes | `voice/callClient.js` | partial | `voice/callClient.test.js` |
| localStorage | `pushDisabled` | Notifications turned off here | yes | `services/pushService.js` | missing | `services/pushService.test.js` |
| localStorage | `notificationPromptDismissed` | The notification banner was dismissed | yes | `components/NotificationPrompt.jsx` | missing | `components/NotificationPrompt.test.jsx` |
| localStorage | `recoveryPromptDismissed` | The recovery code banner was dismissed | no | `components/RecoveryPrompt.jsx` | missing | `components/RecoveryPrompt.test.jsx` |
| localStorage | `showMemberList` | Guild member list open | yes | `components/guild/GuildView.jsx` | done | `components/guild/GuildView.test.jsx` |
| localStorage | `voiceChatOpen` | Voice channel's chat open | yes | `components/guild/GuildView.jsx` | done | `components/guild/GuildView.test.jsx` |
| localStorage | `showGroupMembers` | Group member list open | yes | `components/group/GroupDm.jsx` | missing | by hand: change it, reload |
| localStorage | `collapsedCategories` | Folded categories | no | `components/guild/GuildSidebar.jsx` | missing | `components/guild/GuildSidebar.test.jsx` |
| localStorage | `guildChannel:<guild>` | The channel last open in each guild | no | `utils/guildDisplay.js` | missing | `utils/guildDisplay.test.js` |
| localStorage | `taskCollapsed:<channel>` | Folded tasks | no | `components/guild/ListChannelView.jsx` | missing | `components/guild/ListChannelView.test.jsx` |
| localStorage | `openGuildFolders<server>` | Which guild folders are open | yes | `utils/guildFolders.js` | missing | `utils/guildFolders.test.js` |
| localStorage | `epubPosition:<book>` | Where a book was left | no | `utils/epubPosition.js` | done | by hand: change it, reload |
| localStorage | `epubTextSize` | Book text size | yes | `utils/epubPosition.js` | done | by hand: change it, reload |
| localStorage | `pdfPosition:<file>` | Where a PDF was left | no | `utils/pdfPosition.js` | done | `utils/pdfPosition.test.js` |
| localStorage | `pdfZoom` | PDF zoom | yes | `utils/pdfPosition.js` | missing | `utils/pdfPosition.test.js` |
| localStorage | `emojiFrequent, emojiSkinTone` | Old copies, moved to the account then removed | removed | `emoji/emojiUsage.js` | missing | `emoji/emojiUsage.test.js` |
| localStorage | `privateKey` | From before the keys moved to IndexedDB: only removed | removed | `services/keyStore.js` | missing | `services/keyStore.test.js` |
| localStorage | `interactionMode` | No longer used: only removed | removed | `App.jsx` | missing | `App.test.jsx` |
| sessionStorage | `voicaw-suspended` | Why the account was suspended, shown once | yes, on purpose | `components/Login.jsx` | missing | `components/Login.test.jsx` |
| sessionStorage | `voiceResume` | Rejoining voice after a reload | no | `voice/voiceClient.js` | n/a (browser) | `voice/voiceClient.test.js` |
| IndexedDB | `voicaw-keys` | Your keys, non-extractable | no | `services/keyStore.js` | missing | `services/keyStore.test.js` |
| IndexedDB | `voicaw-contacts` | Contacts' keys pinned on first use, and verified marks | yes, on purpose: a changed key must still be noticed | `services/contactKeys.js` | missing | `services/contactKeys.test.js` |
| IndexedDB | `voicaw-groups` | Checked group names and keys | no | `services/groupCache.js` | missing | `services/groupCache.test.js` |
| IndexedDB | `voicaw-search` | The search copy, encrypted (its matching is in the Rust core, the storage isn't) | no | `services/searchIndex.js` | missing | `services/searchIndex.test.js` |
| IndexedDB | `voicaw-offline` | The offline copy, encrypted | no | `services/offlineCopy.js` | missing | `services/offlineCopy.test.js` |
| IndexedDB | `voicaw-settings` | What the service worker reads too: server, notificationPreviews, language, push secret, pendingCallAction | partly | `services/settingsStore.js` | missing | by hand: change it, reload |
| Cache | `workbox precache` | The app itself, for opening without a network | yes | `service-worker.js` | missing | by hand: change it, reload |
| Cache | `emoji-<version>` | Emoji pictures | yes | `service-worker.js` | missing | by hand: change it, reload |
| Cache | `pdfjs-<version>` | PDF.js data | yes | `services/pdf/pdfjsData.js` | missing | `services/pdf/pdfjsData.test.js` |
| memory | `(drafts, unsent, forwards, a share)` | Kept while the app is open, never written down | no | `services/draftStore.js` | missing | `services/draftStore.test.js` |
| account | `/preferences` | Settings that follow the account | on the server | `utils/preferences.js` | missing | by hand: change it, reload |
| account | `/emoji-usage` | Frequently used emoji and skin tone, encrypted | on the server | `emoji/emojiUsage.js` | missing | `emoji/emojiUsage.test.js` |
| account | `/dictionary` | Your spellcheck words, encrypted | on the server | `spellcheck/personalDictionary.js` | missing | `spellcheck/personalDictionary.test.js` |
| account | `/conversation-settings` | Pinned and muted conversations | on the server | `hooks/useConversationSettings.js` | missing | by hand: change it, reload |

## Desktop and Android bridges

| App | Method or event | Used in | Status | Verify |
|---|---|---|---|---|
| Desktop | `platform` | `components/DesktopTitleBar.jsx`, `components/Settings.jsx`, `components/VoiceSettings.jsx`, `components/voice/ScreenPicker.jsx` | missing | `components/DesktopTitleBar.test.jsx`, `components/voice/ScreenPicker.test.jsx` |
| Desktop | `getInfo` | `components/AppUpdateSettings.jsx` | missing | by hand in the app itself |
| Desktop | `login` | `components/DesktopAppSettings.jsx`, `hooks/useDesktopApp.js`, `services/pushService.js` | missing | `services/pushService.android.test.js` |
| Desktop | `notify` | `hooks/useDesktopApp.js`, `services/attachmentSave.js` | missing | `hooks/useDesktopApp.test.jsx`, `services/attachmentSave.test.js` |
| Desktop | `closeNotification` | `services/pushService.js` | missing | `services/pushService.test.js` |
| Desktop | `setUnread` | `hooks/useDesktopApp.js` | missing | `hooks/useDesktopApp.test.jsx` |
| Desktop | `getSettings` | `components/DesktopAppSettings.jsx`, `voice/voiceClient.js` | missing | `components/DesktopAppSettings.test.jsx`, `voice/voiceClient.test.js` |
| Desktop | `updateSettings` | `components/DesktopAppSettings.jsx` | missing | `components/DesktopAppSettings.test.jsx` |
| Desktop | `checkForUpdates` | `components/AppUpdateSettings.jsx` | missing | by hand in the app itself |
| Desktop | `installUpdate` | not found by name in `client/src` | missing | by hand in the app itself |
| Desktop | `getScreenSources` | `components/voice/ScreenPicker.jsx` | missing | `components/voice/ScreenPicker.test.jsx` |
| Desktop | `chooseScreenSource` | `components/voice/ScreenPicker.jsx` | missing | `components/voice/ScreenPicker.test.jsx` |
| Desktop | `startStreamSound` | `voice/voiceClient.js` | missing | by hand in the app itself |
| Desktop | `stopStreamSound` | `voice/voiceClient.js` | missing | by hand in the app itself |
| Desktop | `processSound` | `voice/voiceClient.js` | partial (tried by GitHub, not yet in a call) | `voice/voiceClient.test.js` |
| Desktop | `gameCapture` | `components/voice/ScreenPicker.jsx`, `voice/gameCapture.js`, `voice/voiceClient.js` | partial (not tried with a real game) | `voice/gameCapture.test.js`, `voice/voiceClient.test.js` |
| Desktop | `paste` | `utils/editActions.js` | missing | by hand in the app itself |
| Desktop | `spelling` | `components/Settings.jsx`, `utils/editActions.js` | missing | `components/Settings.test.jsx` |
| Desktop | `setSpellingWords` | `spellcheck/personalDictionary.js` | missing | by hand in the app itself |
| Desktop | `fetchPage` | `services/linkPreviewService.js` | partial | `services/linkPreviewService.test.js` |
| Desktop | `saveFile` | `services/attachmentSave.js` | partial | `services/attachmentSave.test.js` |
| Desktop | `downloads` | `hooks/useDesktopDownloads.js`, `services/attachmentSave.js` | missing | `services/attachmentSave.test.js` |
| Desktop | `getActivities` | `hooks/useDesktopApp.js` | missing | `hooks/useDesktopApp.test.jsx` |
| Desktop | `setOverlayVoice` | `hooks/useGameOverlay.js` | missing | by hand in the app itself |
| Desktop | `setPushToTalk` | `hooks/useDesktopApp.js` | missing | by hand in the app itself |
| Desktop | `getWindowState` | `hooks/useDesktopWindow.js` | missing | by hand in the app itself |
| Desktop | `windowAction` | `components/DesktopTitleBar.jsx` | missing | `components/DesktopTitleBar.test.jsx` |
| Desktop | `onWindowState` | `hooks/useDesktopWindow.js` | missing | by hand in the app itself |
| Desktop | `onActivities` | `hooks/useDesktopApp.js` | missing | `hooks/useDesktopApp.test.jsx` |
| Desktop | `onDownload` | `hooks/useDesktopDownloads.js` | missing | by hand in the app itself |
| Desktop | `onNavigate` | `hooks/useDesktopApp.js` | missing | `hooks/useDesktopApp.test.jsx` |
| Desktop | `onShortcut` | `hooks/useDesktopApp.js` | missing | `hooks/useDesktopApp.test.jsx` |
| Desktop | `onPushToTalk` | `hooks/useDesktopApp.js` | missing | by hand in the app itself |
| Desktop | `onUpdateReady` | not found by name in `client/src` | missing | by hand in the app itself |
| Desktop | `onUpdateProgress` | not found by name in `client/src` | missing | by hand in the app itself |
| Android | `apiRequest` | `utils/androidApi.js` | missing | `utils/androidApi.test.js` |
| Android | `forgetApiLogin` | `utils/androidApi.js` | missing | `utils/androidApi.test.js` |
| Android | `releaseKeyboardContent` | `services/keyboardContent.js` | missing | `services/keyboardContent.test.js` |
| Android | `checkNotifications` | `utils/android.js` | missing | by hand in the app itself |
| Android | `requestNotifications` | `utils/android.js` | missing | by hand in the app itself |
| Android | `getPushToken` | `utils/android.js` | missing | by hand in the app itself |
| Android | `setLoggedOut` | `utils/android.js` | missing | by hand in the app itself |
| Android | `getPushLog` | `components/AndroidAppSettings.jsx` | missing | by hand in the app itself |
| Android | `setOngoing` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android | `clearOngoing` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android | `stopRinging` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android | `keepScreenOn` | `utils/keepScreenOn.js` | n/a (Android) | `utils/keepScreenOn.test.js` |
| Android | `setSystemBars` | `utils/android.js` | missing | by hand in the app itself |
| Android | `openSettings` | `components/AndroidAppSettings.jsx`, `components/AttachPanel.jsx` | missing | `components/AttachPanel.test.jsx` |
| Android | `checkForUpdate` | not found by name in `client/src` | missing | by hand in the app itself |
| Android | `installUpdate` | not found by name in `client/src` | missing | by hand in the app itself |
| Android | `saveFileStart` | `utils/android.js` | missing | `utils/android.test.js` |
| Android | `saveFileAppend` | `utils/android.js` | missing | `utils/android.test.js` |
| Android | `saveFileFinish` | `utils/android.js` | missing | `utils/android.test.js` |
| Android | `saveFileCancel` | `utils/android.js` | missing | `utils/android.test.js` |
| Android | `showToast` | `utils/android.js` | missing | by hand in the app itself |
| Android | `mediaAccess` | `utils/android.js` | missing | by hand in the app itself |
| Android | `requestMediaAccess` | `utils/android.js` | missing | by hand in the app itself |
| Android | `listMedia` | `utils/android.js` | missing | by hand in the app itself |
| Android | `fetchPage` | `services/linkPreviewService.js` | missing | `services/linkPreviewService.test.js` |
| Android | `mediaThumbnail` | `utils/android.js` | missing | by hand in the app itself |
| Android event | `share` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android event | `callAction` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android event | `navigate` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android event | `updateResult` | `utils/appUpdate.js` | missing | by hand in the app itself |
| Android event | `keyboardContent` | `hooks/useAndroidApp.js` | missing | by hand in the app itself |
| Android event | `updateProgress` | `utils/appUpdate.js` | missing | `utils/appUpdate.test.js` |
| Overlay | `platform` | `overlay/Overlay.jsx` | missing | `overlay/Overlay.test.jsx` |
| Overlay | `onState` | `overlay/Overlay.jsx` | missing | `overlay/Overlay.test.jsx` |
| Overlay | `onToast` | `overlay/Overlay.jsx` | missing | `overlay/Overlay.test.jsx` |
| Overlay | `send` | `overlay/Overlay.jsx` | missing | `overlay/Overlay.test.jsx` |

## Phase 1: Foundations

Text, dates, languages, themes, settings kept on the device, errors, the native bridges. Imports next to nothing.

### `contexts.js`

**missing** · 48 lines · App-wide contexts, in their own module so component files only export components (which keeps Vite's hot reload working).

Verify: no test of its own; through `src/App.test.jsx`, `src/components/Activities.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Opens the EPUB or PDF reader (ReaderProvider): 'openReader({ kind: 'epub' \| 'pdf', name, load(onProgress) -> Promise&lt;Blob>, positionKey })'. | done | line 22 |
| Guild channels that '&lt;#id>' mentions name (Layout): 'channels' ({ id: { id, guildId, name, type, private } }: every channel you can see in the guilds opened so far) and… | done | line 27 |
| Whether what's drawn inside is from an NSFW guild channel (GuildView, GuildSearch): its media is covered until clicked, unless Settings turns that off (hooks/useMediaCover.js). | missing | line 34 |
| Threads of the guild text channel on screen (GuildView): 'openThread(threadId)' shows one beside the channel, 'createThread(msg)' asks for a name and starts one from a message… | missing | line 38 |

### `utils/mobilePanes.js`

**missing** · 34 lines · Phone layout: which of the two panes is showing, the list (rail + conversations or channels) or the content (the chat).

Verify: no test of its own; through `src/App.test.jsx`, `src/components/DmMenu.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A showContent() nobody heard: the panes are off (Settings, the developer portal...) and the navigation made with it turns them on. useSwipePanes takes it when they do, so a chat… | missing | line 6 |

### `utils/overlayHistory.js`

**missing** · 89 lines · The history entries of what's shown over the page and closed by Back (menus, panels, viewers: hooks/useBackCloses.js, ImageViewerProvider, ReaderProvider).

Verify: no test of its own; through `src/hooks/useSwipePanes.test.jsx`, `src/utils/phoneHistory.test.js`; on screen through `node e2e/logoutoffline.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| How many entries on top belong to something already closed. | missing | line 16 |
| How long a closed one's entry stays before it's taken out. | missing | line 41 |
| It closed: its entry is taken out in a moment, or, if something else is over it by then (its menu item opened a thread, Settings...), gone past when Back lands on it. | missing | line 48 |
| The router just replaced the entry of something shown over a page (a menu's Message goes to another chat), 'count' of them being stacked there: the page it was over would still be… | missing | line 59 |
| Capturing, and added before anything else listens (on import), so it comes first. | missing | line 77 |

### `utils/phoneHistory.js`

**missing** · 43 lines · Phones: Back works as in Discord's app, never like a browser's.

Needs: `utils/overlayHistory.js`

Verify: `npx vitest run src/utils/phoneHistory.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| phoneHistory > knows the chat pages | missing | unit |
| phoneHistory > replaces the entry only from one chat page to another | missing | unit |
| The pages with the list and the chat (Layout's phone panes). | missing | line 15 |

### `utils/lastChat.js`

**done** · 63 lines · The chat the app reopens on (on this device): the last DM, group DM, conversation with a bot, Notes or guild viewed.

Native: `client/src/last.rs`, `app/src/home.rs`; sealed on the disk. `node native/compare/starting.mjs`. A guild that's gone comes with E3.

Verify: `npx vitest run src/utils/lastChat.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| last chat > knows which pages are chats | done | unit |
| last chat > keeps a guild without its channel | done | unit |
| last chat > remembers the last chat, not the pages after it | done | unit |
| last chat > remembers the last DM page apart, Friends included | done | unit |
| last chat > forgets a gone chat only where it is remembered | done | unit |
| last chat > ignores a stored value that is not a chat | done | unit |
| The page a path is a chat on, or null if it isn't one. | done | line 14 |
| The DM-side page a path is, or null if it isn't one. | done | line 21 |
| Forgets a chat that's gone: wherever it's remembered, or everything without one. | done | line 53 |

### `utils/locale.js`

**missing** · 19 lines · The user's language (BCP 47, e.g. 'en-GB'): the browser's (on a computer, the system's), or British English if it has none.

Verify: `npx vitest run src/utils/locale.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| userLocale > is the browser's language | missing | unit |
| userLocale > is British English without one (or with a broken one) | missing | unit |

### `i18n/core.js`

**partial** · 67 lines · What the page's i18n (index.js) and the service worker's (worker.js) share: the languages, which one this device uses, and setting up i18next.

Verify: no test of its own; through `src/i18n/keys.test.js`, `src/i18n/worker.test.js`; on screen through `node e2e/logoutoffline.mjs`

Native: `voicaw-client` `i18n.rs` has the languages, picking the system's and all lookups. Not there: asking the system, keeping a choice, redrawing when it changes.

| Behaviour or edge case | Status | From |
|---|---|---|
| The browser's (on a computer, the system's) language if we have it, else British English. | missing | line 30 |
| Changing language reloads the app, so everything (module-level labels too) is redrawn in it. | missing | line 42 |
| Private mode: only this page load changes, which the reload undoes. | n/a (no private mode) | line 49 |

### `i18n/index.js`

**partial** · 39 lines · The app's text. Each language is a folder (en-GB/, ru/, ja/, th/) with one file per area of the app ({ "settings": { ... } } in settings.json), and keys start with the area: t('settings.privacy.title').

Needs: `i18n/core.js`

Verify: `npx vitest run src/i18n/keys.test.js src/i18n/loading.test.js src/i18n/runtimeKeys.test.js`

Native: `i18n.rs`, checked against i18next by `native/vectors/i18n.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| translations > has every key the code uses | missing | unit |
| translations > keeps each area in its own file, in every language | n/a (the same files) | unit |
| translations > looks strings up synchronously | done | unit |
| loading translations > loads only the chosen language beside British English, before anything can look a string up | n/a (nothing is loaded) | unit |
| loading translations > keeps to British English alone when that is the language | n/a (nothing is loaded) | unit |
| translations built at run time > names and describes every permission, in a group | missing | unit |
| translations built at run time > labels every channel override, for every channel type | missing | unit |
| translations built at run time > has a sentence for each kind of channel | missing | unit |
| translations built at run time > describes every audit log action | missing | unit |
| The loaded languages' strings: British English, and LANGUAGE if it's another one (if it can't be loaded, the app is in British English this time). | n/a (nothing is loaded) | line 18 |
| Translate a key: t('settings.privacy.title'), t('guilds.members', { count }). | done | line 34 |

### `utils/dateFormat.js`

**partial** · 183 lines · How dates and times are shown, chosen per device in Settings → Date & time (localStorage 'dateFormat').

Needs: `utils/locale.js`, `i18n/index.js`

Verify: `npx vitest run src/utils/dateFormat.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| dateFormat > formats dates each way | done | unit |
| dateFormat > is automatically the browser's way, or British without a language | done | unit |
| dateFormat > reads typed dates back, in the order they are shown | done | unit |
| dateFormat > formats times in 12 or 24 hours, with seconds if asked | done | unit |
| dateFormat > puts both together, and takes unix milliseconds too | done | unit |
| dateFormat > writes the month out for day dividers, in the chosen order | done | unit |
| The date in words, for the day dividers in chats: 11 September 2026, or September 11, 2026 for month first (the browser's way when automatic; 2026-09-11 when that's chosen). | missing | line 101 |
| The time alone: 4:37 PM or 16:37 (or the browser's way), with seconds if asked. | missing | line 114 |
| The day and month in words, without the year: 6 October (or October 6). | missing | line 135 |
| When something happens, in words: Tuesday 6 October 2026, 20:00 (scheduled events). | missing | line 149 |
| The current choice ({ date, time }), redrawing the component when it changes. | missing | line 179 |

### `utils/offlineMode.js`

**missing** · 36 lines · Offline mode (Offline copy, docs/messages.md): the app started without reaching the server, and shows what services/offlineCopy.js saved, read-only.

Verify: no test of its own; through `src/AuthProvider.test.jsx`, `src/components/Layout.test.jsx`; on screen through `node e2e/errors.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A request that failed for want of the server (no answer, or the proxy saying the API is down or restarting), not because the server refused it. | missing | line 29 |

### `services/settingsStore.js`

**missing** · 48 lines · Per-device settings the service worker needs too (it can't read localStorage), kept in IndexedDB.

Verify: no test of its own; through `src/services/callNotificationActions.test.js`, `src/services/pushNotifications.test.js`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Show decrypted message text in notifications (otherwise just who it's from). | missing | line 8 |

### `utils/server.js`

**missing** · 164 lines · Which Voicaw server this app talks to: the one it was built for (VITE\_API\_BASE\_URL and VITE\_WS\_URL), or another chosen on the login screen ({ api, ws }, 'localStorage server', also in settingsStore for the service worker, which can't read localStorage).

Needs: `services/settingsStore.js`

Verify: `npx vitest run src/utils/server.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| apiUrlFromInput > makes the API address from a host, a URL or a path | missing | unit |
| apiUrlFromInput > refuses what is not a web address | missing | unit |
| findServer > checks the server's config and takes its websocket, else /api/socket | missing | unit |
| findServer > refuses unencrypted servers, except on this computer | missing | unit |
| findServer > doesn't take an unencrypted websocket from an encrypted server's config | missing | unit |
| findServer > says why when there is no Voicaw server there | missing | unit |
| the chosen server > is the built-in one until another is saved, and keeps stored data apart | missing | unit |
| the chosen server > saves the built-in server, typed in again, as no choice | missing | unit |
| the chosen server > ignores a saved choice that is not a server | missing | unit |
| the chosen server > ignores a saved unencrypted server that is not this computer (chosen before it was refused) | missing | unit |
| How long the login screen waits for a server to answer before saying it can't reach it. | missing | line 10 |
| Whether a URL's host is this computer: the only place a server may be reached unencrypted (http:, ws:), for someone running their own. | missing | line 22 |
| A saved choice, if it's still a well-formed one (and encrypted, unless it's this computer). | missing | line 33 |
| What keeps data this device stores across logins apart per server (user ids are only unique on one server): nothing for the built-in server, so what's already stored stays where… | missing | line 77 |
| The websocket of a server whose /api/config doesn't name one: /api/socket on the same host (the server takes the app's websocket on any path but /api/gateway, so a proxy… | missing | line 112 |
| Asks the server at what was typed for its config, to check it's a Voicaw server. | missing | line 121 |
| Whether 'server' ({ api }) is the built-in one, typed in again. | missing | line 152 |

### `utils/android.js`

**missing** · 163 lines · The Android app (mobile/): 'android' is its native plugin (mobile/android/.../VoicawPlugin.java), or null anywhere else.

Verify: `npx vitest run src/utils/android.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the Android app bridge > is only there in the app | missing | unit |
| the Android app bridge > shows an ongoing-call notification only while in voice | missing | unit |
| the Android app bridge > only updates the notification when what it shows changes | missing | unit |
| the Android app bridge > sends a saved file to the app in base64 pieces | missing | unit |
| the Android app bridge > asks for a "Download complete" notification with the words given | missing | unit |
| the Android app bridge > throws away a file it could not finish sending | missing | unit |
| the Android app bridge > saves a stream, SAVE\_CHUNK at a time whatever its pieces | missing | unit |
| the Android app bridge > cancels a stream that fails | missing | unit |
| What the app last said about notifications on this phone: { permission: 'granted' \| 'denied' \| 'prompt', fullScreen (may ring over the lock screen), push (Firebase is set up in… | missing | line 13 |
| The subscription the server keeps for this phone (server/push.js 'sendFcm'): its Firebase token, and the key it encrypts each push with, so Firebase only relays ciphertext. | missing | line 37 |
| Whether the phone drops pushes unseen (PushService.java): set by every logout, since one that can't reach the server leaves this phone's token registered to the account; cleared… | missing | line 46 |
| The ongoing-call notification ('title': what the voice bar links to, 'status': its state, 'labels': the buttons' text) or null when not in voice. | missing | line 58 |
| The colour behind Android's status and navigation bars, and whether their icons go dark (a light theme): the app pads itself clear of the bars (MainActivity), so this is what… | missing | line 78 |
| Saves 'source' to the phone's Downloads folder as 'name' (VoicawPlugin 'saveFile\*'): the WebView ignores &lt;a download>, and only the page can read its blob: URLs. | missing | line 99 |
| The phone's photos and videos, for the message box's + panel (VoicawPlugin '\*Media\*', Media.java). | missing | line 136 |
| The file itself, read by the page through Capacitor's server ('\_capacitor\_content\_'), which serves the app's content:// files: only once it's picked. | missing | line 148 |

### `utils/androidApi.js`

**missing** · 117 lines · The Android app's requests to the API, made by its native side with the login it keeps (mobile/.../ApiLogin.java), as the desktop app's main process does (electron/apiLogin.js): the page never holds the token.

Needs: `utils/server.js`, `utils/android.js`

Verify: `npx vitest run src/utils/androidApi.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `abort` on signal |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| the Android app making the requests (androidApi) > is there in the Android app | missing | unit |
| the Android app making the requests (androidApi) > sends the request as the page made it, naming its session, and parses the answer | missing | unit |
| the Android app making the requests (androidApi) > turns a refusal into an axios error with the response, as the browser would | missing | unit |
| the Android app making the requests (androidApi) > out of reach: no response (offline); too slow: a timeout | missing | unit |
| the Android app making the requests (androidApi) > sends FormData as the bytes and type a browser would | missing | unit |
| the Android app making the requests (androidApi) > a cancelled request stops waiting | missing | unit |
| the hidden notification page (VoicawNotifyHost) > asks the host and takes its answer back | missing | unit |
| Whether this page's requests to the API go through the Android app. | missing | line 17 |
| Logged out on this phone without the server: the kept token goes too. | missing | line 45 |
| an older app: nothing kept | missing | line 49 |
| Aborted while the body was being read: the event has already gone. | missing | line 74 |

### `utils/loginToken.js`

**missing** · 203 lines · What a login token ("&lt;JWT>", server/auth.js) says: { id, username, sid }, or null.

Needs: `utils/server.js`, `utils/androidApi.js`

Verify: `npx vitest run src/utils/loginToken.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| loginRejected > is a 401, or a 403/404 that is the API's own error | missing | unit |
| loginRejected > isn't a proxy's page, another status or no answer | missing | unit |
| loginRejected > isn't another login having replaced this one (409 login\_changed) | missing | unit |
| saved logins > reads the claims, or null | missing | unit |
| saved logins > counts a renewed token as the same login, another session as not | missing | unit |
| saved logins > counts only the very same token, or the same cookie session, as the saved one | missing | unit |
| saved logins > sends a token as Bearer, a cookie login by naming its session | missing | unit |
| the saved login > keeps a cookie login as what it says, never a token | missing | unit |
| the saved login > in the Android app, keeps only what the login says, never the token | missing | unit |
| the saved login > in the Android app, forgetting the login tells the app to forget its token | missing | unit |
| the saved login > in a browser, forgetting the login has no app to tell | missing | unit |
| the saved login > keeps the newer login when storage goes back to an older one of the same account | missing | unit |
| the saved login > takes another account's login, a newer one, and none (logged out) as they are | missing | unit |
| the saved login > forgets it on logout, so an older one coming back is not replaced by it | missing | unit |
| the saved login > still reads a token saved before the cookie (until it is moved), and another server keeps tokens | missing | unit |
| in the desktop app, whose main process keeps the token > uses the app's copy, whatever localStorage went back to | missing | unit |
| in the desktop app, whose main process keeps the token > hands the app a token an older version kept in localStorage, and forgets it there | missing | unit |
| in the desktop app, whose main process keeps the token > stays logged out after a logout, even if localStorage brings a login back | missing | unit |
| in the desktop app, whose main process keeps the token > falls back to localStorage when the app can’t answer | missing | unit |
| The saved login (security audit follow-up, 2026-11-20). | missing | line 15 |
| Whether two saved logins are the same login session: a renewed token (a day old, server/auth.js) keeps its session id. | missing | line 49 |
| Read and written only through these. In a browser localStorage's 'login' (cookie mode) or 'token' (another server, or saved by an older app and not yet moved into the cookie). | missing | line 65 |
| The desktop app's copy: a login, null (logged out), or undefined (no desktop app, not cookie mode, or it never kept a login: localStorage's is used then). | missing | line 77 |
| The desktop app's main process takes over a token an older version kept in localStorage. | missing | line 107 |
| The main process saved the login itself from the server's answer; only logging out (or a token from before the cookie, being moved) is said to it. | missing | line 122 |
| The Android app's native side forgets its copy (a logout that couldn't reach the server). | missing | line 128 |
| Whether a failed request means the server refused this login, so the device should forget it: a 401, or a 403/404 that is the API's own JSON error (server/auth.js answers a… | missing | line 174 |
| The server says this page's login isn't the one the device has now (another tab logged out and in again): the page reloads with the new one (App). | missing | line 189 |

### `utils/privacy.js`

**missing** · 78 lines · Settings → Privacy, per device (localStorage 'privacy', JSON; never sent to the server).

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

### `utils/connection.js`

**done** · 49 lines · Whether Voicaw can be reached right now, while the app is in use (the connection strip, ConnectionStrip.jsx; Errors in docs/client.md).

Native: `client/src/server/reach.rs`, `app/src/connection.rs`. `node native/compare/pieces.mjs`.

Verify: `npx vitest run src/utils/connection.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| connection > doesn't count the socket until it has been online (the app starting) | done | unit |
| connection > counts a request without an answer until one gets an answer, or the socket opens | done | unit |
| ws-client.js: 'online' \| 'connecting' \| 'offline', and when it tries again (ms), if it will. | done | line 21 |
| True while Voicaw can't be reached (errors of the 'offline' kind needn't each say so then). | done | line 33 |

### `utils/errors.js`

**done** · 114 lines · What went wrong, in people's words (Errors in docs/client.md).

Native: `client/src/server/failure.rs`, `client/src/problem.rs`. Its tests.

Needs: `i18n/index.js`, `utils/dateFormat.js`

Verify: `npx vitest run src/utils/errors.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| errorKind > tells whose problem it is | done | unit |
| errorText > never shows axios's own words | done | unit |
| errorText > keeps the server's own reason for its rules, with a fallback | done | unit |
| errorText > keeps logging in's reason for a 401; a lost login says logged out | done | unit |
| errorText > uses the fallback for device errors and reasonless refusals only | done | unit |
| errorText > passes on the device's own errors, already in words | done | unit |
| errorText > has words for every kind | done | unit |
| describeError > says whether trying again can help, with details for a bug report | done | unit |
| Kinds where the same request may work a moment later. | done | line 16 |
| A 503 from our own server says why ("Voice isn't set up yet"); nginx's has no JSON. | done | line 33 |
| fetch() rejecting: the network, not a server answer. | done | line 42 |
| One sentence (or two) saying what happened, for anywhere that shows a line of text. | done | line 48 |
| Logging in answers 401 with its reason ("Wrong two-factor code"); a request whose login is gone gets the server's technical one, which means: logged out. | done | line 59 |
| Everything an error component needs. 'err' may also be a string (an error already in words). | done | line 96 |
| An error in words with a code an error component can act on: 'no\_keys' (this device has no encryption keys: Log out and back in), 'offline\_not\_saved' (offline, and this chat isn't… | done | line 108 |

### `utils/desktop.js`

**missing** · 62 lines · The desktop app (electron/): 'desktop' is its bridge (electron/preload.js), or null in a browser.

Verify: `npx vitest run src/utils/desktop.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| unreadSummary > counts DMs, group messages and mentions; a dot only for those | missing | unit |
| acceleratorFromEvent > names a key with its modifiers | missing | unit |
| acceleratorFromEvent > allows a function key alone, but no other plain key | missing | unit |
| describeAccelerator > reads like the platform writes shortcuts | missing | unit |
| What the tray, the taskbar/dock and the browser tab show: 'count' is what Discord counts (unread DMs and group messages, and mentions in guilds), 'dot' whether that's any. | missing | line 8 |
| An Electron accelerator ("CommandOrControl+Shift+M") for a key press, or null while only modifiers are held (or for a key it can't name). | missing | line 19 |

### `sounds/soundList.js`

**partial** · 81 lines · Every sound the app plays: Discord's set, for the things Voicaw has.

Native: `client/src/sounds.rs`. The message sound comes with notifications (E6), their names with Settings (E5).

Verify: no test of its own; through `src/sounds/sounds.test.js`; on screen through `node e2e/sounds.mjs`, `node e2e/iphonesounds.mjs`

### `voice/pushToTalkKeys.js`

**partial** · 71 lines · The keys and mouse buttons push to talk can use (Settings → Voice & video), saved as the browser's KeyboardEvent.code ("KeyV", "ControlLeft", "Backquote"), so the key is the same whatever the keyboard layout, or "Mouse3" (middle), "Mouse4" (back), "Mouse5" (forward).

Native: `desktop/src/keys.rs`.

Needs: `i18n/index.js`

Verify: no test of its own; through `src/voice/audioSettings.test.js`, `src/voice/pushToTalk.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| What these keys print, on a UK/US keyboard (shown as they are, not translated). | missing | line 18 |
| The key a keyboard event is about, if push to talk can use it. | done | line 44 |
| The mouse button a mouse event is about, if push to talk can use it. | done | line 49 |

### `voice/userVolumes.js`

**done** · 101 lines · How loud each person is on this device (like Discord's User Volume and Stream Volume): 0–200% of their voice, and separately of their screen share's sound, on top of the output volume (audioSettings.js).

Uses, from later phases: `voice/audioSettings.js` (2). Leave those parts out until then.

Needs: `utils/server.js`

Native: `client/src/volumes.rs`, `app/src/calling/mix.rs`; `app/tests/calling.rs`, `node native/compare/calling.mjs`, `compare/watching.mjs`.

Verify: `npx vitest run src/voice/userVolumes.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `storage` on window |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| stream volumes > are kept apart from the person’s own volume | done | unit |
| cleanUserVolumes > keeps user ids with volumes, clamped to 0–200%, and drops 100% | done | unit |
| cleanUserVolumes > takes anything else as nothing saved | done | unit |
| playbackVolume > multiplies the output volume by the person’s | done | unit |
| playbackVolume > goes past 100% only through Web Audio, and never past 200% | done | unit |
| playbackVolume > is silent while deafened or at 0% | done | unit |
| canBoostVolume > boosts through Web Audio that can choose the speakers (Chrome) | n/a (browser) | unit |
| canBoostVolume > boosts through Web Audio where no speakers can be chosen at all | n/a (browser) | unit |
| canBoostVolume > plays through Web Audio on iPhones, which ignore a media element’s volume | n/a (browser) | unit |
| canBoostVolume > stops at 100% where only media elements can choose the speakers (Firefox), or without Web Audio | n/a (browser) | unit |
| Whether others' voices play through Web Audio here, so a person can be turned up past 100%: not where the browser can choose the speakers for a media element but not for an… | n/a (browser) | line 15 |
| What a remote track plays at: nothing while deafened, else the output volume times the person's own ('userVolume': their microphone's, or their stream's for a screen share's… | done | line 94 |

### `voice/videoSettings.js`

**partial** · 78 lines · Camera settings on this device (Settings → Voice & video, localStorage 'videoSettings'): which camera.

Needs: `i18n/index.js`

Native: `camera/src` (`cargo test -p voicaw-camera`, `camera/try.sh`), `client/src/voice.rs` (`Choice::camera`). Choosing one comes with Settings (E5).

Verify: `npx vitest run src/voice/videoSettings.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| videoSettings > keeps a saved camera and drops anything else | partial (choosing one comes with E5) | unit |
| videoSettings > asks for the chosen camera, or the front one, at 720p | done | unit |
| videoSettings > asks for a phone's front or back camera once switched, over the chosen one | n/a (phone) | unit |
| The camera as LiveKit takes it: 720p at 30 fps (LiveKit sends it in three sizes, see CAMERA\_PUBLISH), the chosen camera as 'ideal' so a missing one falls back to another, the… | done | line 51 |
| The cameras, as { cameras: [{ id, label }], labelled }. | partial (choosing one comes with E5) | line 67 |

### `voice/streamSettings.js`

**done** · 109 lines · Screen share quality on this device (Settings → Voice & video, the Go Live dialog and the desktop app's picker; localStorage 'streamSettings'), as Discord's: a resolution (720p, 1080p or the screen's own, "source") and a frame rate.

Native: `Quality`, `Limit` in `client/src/streaming.rs`; `app/src/calling/screen.rs`, `app/tests/calling.rs`. `node native/compare/screen.mjs`.

Verify: `npx vitest run src/voice/streamSettings.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| streamSettings > keeps a saved quality and drops anything else | done | unit |
| streamSettings > reads a missing or unknown cap as no cap | done | unit |
| streamSettings > brings a choice above the cap down to it | done | unit |
| streamSettings > captures at most the chosen height, sharp for reading at 15 fps and smooth above | done | unit |
| LiveKit's own default (1080p at 15 fps), so nothing changes for anyone who never picks. | done | line 14 |
| What LiveKit's setScreenShareEnabled takes for 'settings' under 'limit': 'capture' (the browser's capture: at most that height, keeping the screen's shape, never enlarged; a… | done | line 60 |
| LiveKit puts its own 1080p in when 'resolution' is missing, over 'video'; 0x0 is its "no size", which leaves ours. | n/a (browser) | line 73 |

### `voice/streamViewSettings.js`

**done** · 50 lines · Which copy of others' screen shares this device downloads (the viewer's Stream quality, in the stream bar; localStorage 'streamViewQuality').

Native: `ViewQuality` in `client/src/settings.rs`; `app/tests/calling.rs`, `node native/compare/watching.mjs`.

Verify: `npx vitest run src/voice/streamViewSettings.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| streamViewSettings > keeps a known quality and reads anything else as auto | done | unit |
| streamViewSettings > tells listeners of a change, once | done | unit |

### `utils/keepScreenOn.js`

**done** · 27 lines · Keeps the screen from turning itself off until the function returned is called: the Android app's own flag (its WebView has no Screen Wake Lock API; an older app without it just doesn't), else the browser's Screen Wake Lock where there is one.

Native: `desktop/src/awake.rs`; `desktop/tests/awake.rs`, `compare/recording.mjs`.

Needs: `utils/android.js`

Verify: `npx vitest run src/utils/keepScreenOn.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| keepScreenOn > holds the browser's screen wake lock until let go | done | unit |
| keepScreenOn > lets go of a lock granted after it was no longer wanted, and does without one | done | unit |
| keepScreenOn > uses the Android app's own flag | n/a (Android) | unit |
| refused (battery saver, no permission): the screen may still time out | done | line 21 |

### `utils/pdf.js`

**done** · 14 lines · PDFs sent as attachments (docs/uploads.md, PDF reader).

Native: `native/client/src/attachment/kind.rs` (`compare/attaching.mjs`)

Verify: `npx vitest run src/utils/pdf.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| isPdf > knows a PDF by its type or its name | done | unit |
| isPdf > types files the system gave no type by their names | done | unit |
| Whether a file is a PDF: by its type, or by its name (some systems give files no type, and older apps may have sent one as application/octet-stream). | done | line 5 |

### `utils/epub.js`

**done** · 10 lines · EPUB books sent as attachments (docs/uploads.md, EPUB reader).

Native: `native/client/src/attachment/kind.rs` (`compare/attaching.mjs`)

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageFiles.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Whether a file is an EPUB: by its type, or by its name (some systems give .epub files no type, and older apps sent them as application/octet-stream). | done | line 5 |

### `utils/fileTypeFromName.js`

**done** · 11 lines · The type of a file the system gave none: books and PDFs by their names (their readers need it), anything else a plain file.

Native: `native/client/src/attachment/kind.rs` (`compare/attaching.mjs`)

Needs: `utils/pdf.js`, `utils/epub.js`

Verify: no test of its own; through `src/services/attachmentUpload.test.js`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

### `utils/zip.js`

**done** · 125 lines · A .zip read in place, from a Blob or File (the history import's archives, EPUB books): its directory from the end of the file, then each entry's bytes sliced out and inflated by the browser (DecompressionStream) only when asked for, so a big zip is never in memory at once.

Native: `native/client/src/book/zip.rs` (`vectors/books.mjs`)

Verify: `npx vitest run src/utils/zip.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| zip > normalises paths | done | unit |
| zip > reads stored and deflated entries | done | unit |
| zip > refuses an entry over the cap, stored or deflated | done | unit |
| zip > stops inflating past the size the directory gave (a zip bomb) | done | unit |
| zip > refuses a directory with too many entries | done | unit |
| Passes bytes on until more than 'limit' have come, then fails: an entry inflating past the size its directory said (or past the caller's cap) is a zip bomb, or broken. | done | line 34 |

### `services/epub/epubPackage.js`

**done** · 188 lines · An EPUB's package (docs/uploads.md, EPUB reader): the zip, then META-INF/container.xml naming the package file (the OPF), whose manifest lists the book's files, whose spine orders its chapters, and which says where the contents and the cover are.

Native: `client/src/book` (`mod.rs`, `page.rs`), beside today's code on whole and broken books (`vectors/books.mjs`)

Needs: `utils/zip.js`

Verify: no test of its own; through `src/services/epub/epubBook.test.js`, `src/services/epub/epubCover.test.js`; on screen through `node e2e/epubreader.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Books are small; these only keep a broken or hostile file from taking the device's memory. | done | line 9 |
| any one file, once inflated | done | line 10 |
| Parses XML, or null when it isn't well-formed. | done | line 20 |
| A chapter (or any of the book's pages) as a document: XHTML as it should be, else read as HTML (books' XHTML often isn't well-formed). | done | line 26 |
| An address another site's (a scheme, or "//host"), not a file of the book's. | done | line 32 |
| Opens 'blob' as an EPUB: { title, author, manifest (Map id -> { id, path, type, properties }), spine ([{ id, path }]), navPath, ncxPath, coverId, entry(path), text(path, max) }. | done | line 61 |
| The book's contents as [{ label, path, fragment, children }], from its EPUB 3 contents page (the 'nav' marked as the toc) or its EPUB 2 NCX; [] when it has neither. | done | line 145 |

### `services/epub/imageType.js`

**done** · 13 lines · The picture type a book's file really is, from its first bytes, never from what the book's manifest says: only PNG, JPEG, GIF and WebP (pictures a browser can't run), else null.

Native: `client/src/book/mod.rs` for what a chapter shows, `app/src/attaching.rs` for covers

Verify: no test of its own; through `src/services/epub/epubBook.test.js`, `src/services/epub/epubCover.test.js`; on screen through `node e2e/epubreader.mjs`

### `utils/copyId.js`

**partial** · 36 lines · Copy … ID items for right-click menus (users, webhooks, channels, threads, categories, guilds), as in Discord, giving the ids bots see in the bot API (see Ids in docs/bots.md): ours as they are, except categories, a table of their own, offset by CATEGORY\_ID\_BASE (server/discord.js).

Needs: `i18n/index.js`

Native: people's only, in `conversation_menu.rs` and `user_menu.rs`; the rest with E3.

Verify: no test of its own; through `src/components/DmMenu.test.jsx`, `src/components/PageMenus.test.jsx`; on screen through `node e2e/copyids.mjs`, `node e2e/statusemoji.mjs`

### `utils/permissions.js`

**missing** · 160 lines · Guild permissions, as the server has them (server/permissions.js; a server test checks the two match).

Verify: `npx vitest run src/utils/permissions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| role display > uses the highest role's colour, skipping roles without one | missing | unit |
| role display > ranks by the highest role, the owner above all | missing | unit |
| role display > converts colours | missing | unit |
| role display > groups online members under their highest hoisted role, offline apart | missing | unit |
| A category's overrides are copied into channels of every type, so it shows them all (each permission once, with its label in the first type that has it). | missing | line 112 |
| Whether two override lists are the same set (empty ones don't count), as the server's categoryOverrides.js sameOverrides: a channel is synced with its category when they are. | missing | line 118 |

### `utils/levels.js`

**partial** · 53 lines · Levels (server/guildLevels.js): each guild's settings come in its layout ('guild.levels'), each member's XP in the member list ('xp').

Needs: `i18n/index.js`

Native: `Levels` in `client/src/guilds/people.rs`. `cargo test -p voicaw-client guilds::`. Progress comes with the card.

Verify: `npx vitest run src/utils/levels.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| levels > works out levels and progress | partial | unit |
| levels > shortens big numbers without rounding them up | done | unit |
| levels > uses the guild's names, else the app's | done | unit |
| levels > knows when levels are on and XP is shown | missing | unit |
| Whether XP is shown: not when one XP is one level. | missing | line 21 |
| One decimal under 10 (1.2k), none from there (12k, 100k); never rounded up a unit. | done | line 43 |

### `utils/menuPlacement.js`

**missing** · 24 lines · Places a panel of size 'box' by 'anchor' (a rect): below it, or above when there's no room below; 'beside' puts it to the anchor's right instead (a submenu), or its left when there's no room on the right.

Verify: no test of its own; through `src/components/ContextMenu.test.jsx`; on screen through `node e2e/channelmenu.mjs`, `node e2e/forward.mjs`

### `utils/keyboardViewport.js`

**missing** · 147 lines · Phones: keeping the app (and so the message box at its bottom) above the on-screen keyboard.

Verify: `npx vitest run src/utils/keyboardViewport.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `resize` on vv |  | missing | by hand |
| listens | `scroll` on vv |  | missing | by hand |
| listens | `scroll` on window |  | missing | by hand |
| listens | `focusin` on document |  | missing | by hand |
| listens | `focusout` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| keyboardViewport > iOS: sizes the app to the part above the keyboard, and back | missing | unit |
| keyboardViewport > iOS: follows the page sliding while the keyboard is open, never scrolling it back | missing | unit |
| keyboardViewport > iOS: follows the slide as the keyboard comes up, the bottom staying put | missing | unit |
| keyboardViewport > iOS: a slide with no text box focused, or zoomed in, is left alone | missing | unit |
| keyboardViewport > reads the viewport every frame for a moment after focus moves (iOS sends few events then) | missing | unit |
| keyboardViewport > leaves the viewport alone when focus moves between buttons and links | missing | unit |
| keyboardViewport > iOS: without pageTop, follows the scroll plus the offset | missing | unit |
| keyboardViewport > iOS: the app goes back to the top once the keyboard closes, and when stopped | missing | unit |
| keyboardViewport > Android (resizes-content): sees the keyboard though the window shrinks with it | missing | unit |
| keyboardViewport > never takes a height taller than the screen as keyboard-free (Chrome's first 980px layout) | missing | unit |
| keyboardViewport > ignores toolbars, pinch zoom, and starts over on rotation | missing | unit |
| How long the viewport is read every frame after focus moves (longer than the keyboard's animation). | missing | line 34 |
| The keyboard's height now (0 when closed), in CSS px. | missing | line 48 |
| Pinch zoom also shrinks the visual viewport; that isn't a keyboard. | missing | line 53 |
| Never taller than the screen: before the viewport meta applies, Chrome lays the page out 980px wide, and a height seen then would make the keyboard look open for good. | missing | line 55 |
| The screen's height without the keyboard (as far as seen so far). | missing | line 63 |
| Only when it changes: writing a property on the root (even the same value) restyles the whole page, and this runs every frame while focus is moving. | missing | line 93 |
| The slide (the browser showing the focused box, or the user dragging the page): the app moves down to meet the visible part (older browsers have no pageTop: offsetTop plus the… | missing | line 103 |
| The keyboard still coming up: the app's bottom stays where it was. | missing | line 107 |
| Only a text box gaining or losing focus moves the keyboard: a tapped button or link (the chat's back arrow, a conversation in the list) mustn't set off a moment of reading the… | missing | line 121 |

### `utils/useVisualViewport.js`

**missing** · 36 lines · The part of the screen the user can actually see: shrinks when the on-screen keyboard is open.

Needs: `utils/keyboardViewport.js`

Verify: no test of its own; through `src/components/EmojiPicker.test.jsx`; on screen through `node e2e/emojisheets.mjs`, `node e2e/emojiusage.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `resize` on viewport |  | missing | by hand |
| listens | `scroll` on viewport |  | missing | by hand |

### `utils/virtualKeyboard.js`

**missing** · 30 lines · Chromium's VirtualKeyboard API (Chrome, Brave, Edge on Android).

Verify: no test of its own; through `src/components/EmojiPicker.test.jsx`; on screen through `node e2e/emojisheets.mjs`, `node e2e/emojiusage.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `geometrychange` on vk |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Calls 'onChange(rect)' with the keyboard's rectangle (zero height when hidden), now and on every change. | missing | line 20 |

### `utils/reactionPickerPosition.js`

**missing** · 16 lines · Where the floating reaction picker goes (desktop): by the button that opened it, lined up with its right edge, above it if there's room and otherwise below.

Verify: no test of its own; through `src/components/documents/DocChannelView.test.jsx`, `src/components/events/EventEditor.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `services/toasts.js`

**done** · 67 lines · Toasts (Errors in docs/client.md): a failure of something that happens out of view (pinning, reacting, a setting saved from a menu), shown above the message box for a few seconds.

Native: `app/src/toast.rs`. `node native/compare/pieces.mjs`.

Needs: `utils/connection.js`, `utils/errors.js`

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`, `src/services/keyboardContent.test.js`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `utils/webhookUrl.js`

**done** · 9 lines · A webhook's URL, as people paste it into other apps: the app's API address (the same one this app uses, e.g. https://voicaw.com/api/) + webhooks/&lt;id>/&lt;token>, like Discord's.

Needs: `utils/server.js`

Native: `client/src/server/own_links.rs`. `node native/compare/webhooks.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/ChannelWebhooks.test.jsx`; on screen through `node e2e/webhooks.mjs`, `node e2e/webviewposter.mjs`

### `utils/formatBytes.js`

**partial** · 15 lines · A size in bytes as people read it.

Native: `app/src/message_text/attached.rs`

Needs: `i18n/index.js`

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/AttachmentTray.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

### `utils/pipPrefs.js`

**partial** · 45 lines · Settings → Appearance → Picture in picture, per device (localStorage 'pipPrefs'): what a video in a message does when it leaves the screen while playing (services/floatingVideo.js).

Native: `client/src/settings.rs` `PictureInPicture`; its page in Settings comes with E5

Verify: no test of its own; through `src/components/PipSettings.test.jsx`; on screen through `node e2e/video.mjs`, `node e2e/videocorner.mjs`

### `utils/youtube.js`

**partial** · 17 lines · The YouTube video id of a watch, share, shorts, live or embed link, or null.

Verify: no test of its own; through `src/components/UrlPreviews.test.jsx`, `src/utils/linkPreviews.test.js`; on screen through `node e2e/embedprivacy.mjs`, `node e2e/youtubeviewer.mjs`

### `utils/messageDoubleClick.js`

**missing** · 67 lines · What double-clicking (double-tapping, on a touch screen) a message does, per device like the theme (localStorage 'messageDoubleClick', JSON { action, emoji }; never sent to the server): action 'none' (the default: a double-click selects a word, as anywhere), 'reply' (replies to it) or 'react' (toggles your reaction with 'emoji': a standard emoji's text or a custom one's '&lt;:name:id>').

Verify: `npx vitest run src/utils/messageDoubleClick.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `storage` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| double-click on a message > does nothing by default; a choice is kept on this device, and nonsense falls back | missing | unit |

### `utils/timestamps.js`

**missing** · 64 lines · Timestamps, written like Discord's in message text: '&lt;t:unix>' or '&lt;t:unix:style>', unix in seconds.

Needs: `utils/dateFormat.js`

Verify: `npx vitest run src/utils/timestamps.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| timestamps > formats each of Discord's styles in the reader's time and chosen formats | missing | unit |
| timestamps > says how far off a relative one is, counting from now | missing | unit |
| timestamps > writes and checks them as Discord does | missing | unit |
| timestamps > reads as text in plain-text places, leaving anything else as typed | missing | unit |
| timestamps > marks them in messages, but not inside code | missing | unit |
| One clock for every relative timestamp on the page (and in the message box), ticking each second while any is shown. | missing | line 41 |
| The timestamp's text, redrawing the component only when it changes (each second's tick mostly gives the same words). | missing | line 57 |

### `utils/spellcheck.js`

**partial** · 113 lines · Spellcheck while typing, per device: on or off (localStorage 'spellcheck': 'off' turns it off; on by default) and which language (localStorage 'spellcheckLanguage': 'auto', the default, picks from the browser's languages, else one of SPELLCHECK\_LANGUAGES).

Native: `spelling::Choice` in `client/src/spelling.rs`, kept in `settings.rs`; `Spelling::follow_settings`. Its page isn't there (E).

Verify: `npx vitest run src/utils/spellcheck.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| spellcheck > is on by default, and puts it on the page | missing | unit |
| spellcheck > is turned off and on for this device | missing | unit |
| The language our own checker runs in, or null when it isn't the one checking. | missing | line 70 |

### `utils/timePhrase.js`

**done** · 204 lines · "@time tomorrow 8pm" in the message box (see Timestamps in docs/messages.md): the words after @time -> the time they mean (a Date on this device), or null when they can't be read.

Needs: `utils/dateFormat.js`

Native: `client/src/dates/phrase.rs`, `client/src/suggestions.rs`. `node native/vectors/phrases.mjs`: what today's reads.

Verify: `npx vitest run src/utils/timePhrase.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| parseTimePhrase > reads nothing or "now" as now | done | unit |
| parseTimePhrase > reads relative times | done | unit |
| parseTimePhrase > keeps a month at the end of a shorter one | done | unit |
| parseTimePhrase > reads times of day, tomorrow when already gone | done | unit |
| parseTimePhrase > reads days | done | unit |
| parseTimePhrase > reads weekdays, looking forward | done | unit |
| parseTimePhrase > reads dates | done | unit |
| parseTimePhrase > doesn't read what isn't a time | done | unit |
| timeShortcutOf > finds "@time" and the words after it | done | unit |
| timeShortcutOf > ignores "@timer", "a@time" and an "@time" before a mention | done | unit |
| timeShortcutOf > knows "@t" to "@tim" lead there | done | unit |
| 31 January + 1 month: the end of February, not March. | done | line 40 |
| today/tomorrow/yesterday keep the current time when none is given | done | line 89 |
| 25/12/2026, 25.12.26, 12-25-2026 (three numbers, any separator), or 25/12 (only with a slash, so "8.30" stays a time). | done | line 94 |
| "tomorrow at 8": a bare hour, only when it's all that's left. | done | line 135 |
| Words that only join the others. | done | line 141 |
| Only a time, already gone today: tomorrow's. | done | line 167 |
| What's before the cursor in the message box, for "@time": '{ phrase, length }' when it ends with "@time" (phrase null: the people called "time..." are suggested too) or "@time… | done | line 183 |

### `utils/plainText.js`

**missing** · 11 lines · Text that markdown (with every plugin messages use) would draw as one paragraph, exactly as typed: one line of ASCII letters, digits, spaces and a little punctuation.

Verify: `npx vitest run src/utils/plainText.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| isPlainText > takes text that markdown draws as typed, in one paragraph | missing | unit |
| isPlainText > leaves anything markdown or the plugins would change to the parser | missing | unit |

### `utils/flashRow.js`

**missing** · 17 lines · Plays a one-off highlight animation (a CSS class, see dms.css) on a message row, restarting it if it's already running, and takes the class off once it's done.

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| row -> its flash's timer, so a restarted flash isn't cut short | missing | line 3 |
| restarts the animation when it's flashed again | missing | line 7 |
| Touch screens don't hover, and they leave :hover on whatever was tapped last, so message rows there get a brief highlight on a tap instead (dms.css). | missing | line 12 |

### `utils/messageDisplay.js`

**missing** · 64 lines · How messages are laid out, per device like the theme (localStorage 'messageDisplay'): 'cozy', the default (pictures, the name and time above the text), or 'compact' (as Discord's: no pictures, the time, the name and the text on one line).

Verify: `npx vitest run src/utils/messageDisplay.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `storage` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| message display > is cozy by default, and compact once chosen: kept on this device and put on &lt;html> | missing | unit |

### `utils/sidebarWidth.js`

**done** · 47 lines · The width of the column beside the rail on a computer (DM list, a guild's channel list, Settings' sections): one width for all of them, dragged by its right edge, per device.

Verify: `npx vitest run src/utils/sidebarWidth.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `storage` on window |  | n/a (one window) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| sidebar width > keeps to the limits | done | unit |
| sidebar width > leaves room for the page in a narrow window | done | unit |
| sidebar width > reads what was stored, or the default | done | unit |
| What's left for the page beside it (the rail and the chat) is never squeezed below this. | done | line 8 |
| Private mode or storage off: it just isn't remembered. | n/a (no private mode) | line 35 |

### `utils/swallowNextClick.js`

**missing** · 13 lines · Swallows the click that follows lifting a finger or the mouse, so it doesn't press whatever is under it (something that has just closed or moved out of the way).

Verify: no test of its own; through `src/components/ImageViewer.test.jsx`, `src/hooks/useCornerDrag.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/draftviewer.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `click` on window |  | missing | by hand |

### `utils/pageEmbed.js`

**partial** · 151 lines · A link preview from a fetched page, made on this device for an end-to-end encrypted chat (see Link previews in docs/messages.md): the same Discord-shaped embed server/linkPreviews.js makes for guild messages, from the same OpenGraph / Twitter card tags.

Native: `native/client/src/page/card.rs`, checked by `native/vectors/pages.mjs`.

Verify: `npx vitest run src/utils/pageEmbed.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| embedFromHtml > reads a page's OpenGraph and Twitter card | partial | unit |
| embedFromHtml > uses &lt;title> and a small picture by default, and a video file when there is one | partial | unit |
| embedFromHtml > gives nothing for a page that says nothing | partial | unit |
| embedFromHtml > reads hostile pages in linear time | partial | unit |
| embedFromHtml > still finds tags after a "&lt;meta" that is not one, and ignores &lt;titlebar> | partial | unit |
| embedFromHtml > cuts long text | partial | unit |
| embedFromResponse > shows a picture or a video as itself, and a page as its card | partial | unit |
| embedFromResponse > gives nothing for errors and other files | partial | unit |
| A picture or video's { url, width, height }, without the sizes it doesn't have. | partial | line 60 |
| No ">" left: no later tag can close either. | partial | line 83 |
| The text of the first &lt;title>, if it closes. | partial | line 90 |
| "&lt;title>" or "&lt;title ...>", not "&lt;titlebar>". | partial | line 94 |
| What a page says about itself: its &lt;head>'s meta tags and title. | partial | line 104 |
| A big picture under the text when the page asks for one (or has a video), else a small one beside it. | partial | line 134 |
| The embed for 'link' from what the desktop or Android app fetched (utils/pageFetch): { status, url (after redirects), contentType, html (pages only) }, or null. | partial | line 142 |

### `utils/faviconDot.js`

**missing** · 79 lines · The browser tab's icon with a red dot while something counts as unread the way Discord's tab does: unread DMs and group messages, and guild mentions ('unreadSummary''s 'dot'; plain guild messages don't).

Verify: `npx vitest run src/utils/faviconDot.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| setFaviconDot > shows the dotted icon while unread and puts the original back after | missing | unit |
| setFaviconDot > leaves the icon alone when read again before the drawing finishes | missing | unit |
| setFaviconDot > keeps the plain icon if the dot cannot be drawn | missing | unit |

### `utils/keyboardHeight.js`

**missing** · 30 lines · The on-screen keyboard's height on this device, so the mobile emoji panel can take exactly its place.

Needs: `utils/keyboardViewport.js`

Verify: `npx vitest run src/utils/keyboardHeight.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `resize` on viewport |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| keyboard height > falls back to ~40% of the screen before the keyboard has been seen | missing | unit |
| keyboard height > remembers the keyboard height when the keyboard opens | missing | unit |
| keyboard height > measures it when the page shrinks too (Android Chrome, resizes-content) | missing | unit |
| keyboard height > ignores small viewport changes (address bar, not a keyboard) | missing | unit |
| Not innerHeight: on Android it's still short while the keyboard closes for the panel. | missing | line 15 |

### `utils/botPermissions.js`

**missing** · 89 lines · The bot API's permissions, as Discord's bits (server/discord.js PERMISSION\_BITS; a test checks the two match): what the developer portal's invite link asks for and what the authorise page shows.

Needs: `utils/permissions.js`

Verify: `npx vitest run src/utils/botPermissions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| bot permissions > offer exactly the server's mapping of our permissions to Discord's bits | missing | unit |
| bot permissions > turn names into a bitfield and back | missing | unit |
| bot permissions > only lets people grant what they have | missing | unit |
| Whether someone with 'ours' (the app's bits in a guild) can grant permission 'p': only what they have themselves (administrators and owners have everything). | missing | line 86 |

### `utils/appUpdate.js`

**missing** · 229 lines · Tracks whether a newer version of the app is ready, and applies it. main.jsx wires this to the service worker (vite-plugin-pwa's registerSW, in "prompt" mode): a new deploy installs a new service worker, which precaches the new build and then waits; 'applyUpdate()' tells it to take over (dropping the old build's cache) and reloads the page onto the new version.

Needs: `i18n/index.js`

Verify: `npx vitest run src/utils/appUpdate.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `statechange` on incoming |  | missing | unit |
| listens | `visibilitychange` on document |  | missing | unit |
| listens | `online` on window |  | missing | by hand |
| listens | `controllerchange` on navigator.serviceWor |  | missing | by hand |
| listens | `preloadError` on window:vite |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| appUpdate > reports no service worker as unsupported | missing | unit |
| appUpdate > checks the registration and reports whether a new version was found | missing | unit |
| appUpdate > checks again periodically and when the app comes back into view (not too often) | missing | unit |
| appUpdate > applies an available update, reloading if the switch-over does not | missing | unit |
| appUpdate > keeps checking once an update is waiting, so a newer deploy replaces it | missing | unit |
| appUpdate > looks for a newer version before applying, without waiting long | missing | unit |
| appUpdate > doesn't show a dismissed banner again for the same update | missing | unit |
| appUpdate > restarts the desktop app onto the newest version, showing a newer download | missing | unit |
| appUpdate > offers a reload when part of the old build is gone from the server | missing | unit |
| If the new service worker hasn't reloaded the page by then, reload anyway. | missing | line 20 |
| How long updating waits for its last look before applying what it has. | missing | line 24 |
| available: an update is ready to apply; seq: counts them (UpdateBanner's dismissing); reloads: applying it reloads the page (false for the desktop and Android apps, which install… | missing | line 27 |
| Called when an update is ready. 'applyFn' switches to it (and should reload the page, unless 'reloads' is false). | missing | line 51 |
| A newer one turning up while updating (the desktop app's last look) keeps its progress. | missing | line 57 |
| Asks the browser to look for a new version now. | missing | line 79 |
| offline etc.: try again later | missing | line 116 |
| The desktop app updates itself (electron/updater.js): once it has downloaded a new version, "Update now" restarts onto the newest (it looks once more first, and may download a… | missing | line 130 |
| The Android app from updates.voicaw.com (mobile/.../AppUpdater.java) asks there now and then; a new version is only downloaded on "Update" (it's tens of MB, maybe over mobile… | missing | line 153 |
| AppUpdater downloads whatever is newest on "Update", so a check while it does changes nothing. | missing | line 163 |
| Android is asking to install it | missing | line 174 |
| What the desktop or Android update is doing, for UpdateBanner and Settings: null when it isn't and nothing went wrong. | missing | line 181 |
| Cancelled at Android's question, or Android couldn't install it: "Update" again. | missing | line 198 |
| offline etc.: try again later | missing | line 202 |
| Another tab applied an update (this one is now controlled by the new version's service worker), or a lazily loaded part of the app from the old build is gone from the server:… | missing | line 211 |

### `utils/theme.js`

**partial** · 205 lines · The theme, per device (localStorage 'theme': 'light', 'familiar' (Ol' Familiar, Discord's Ash colours), 'halloween', 'christmas', 'slack' (Slack's colours), 'system', or nothing for dark, the default).

Native: `client/src/theme.rs` has every theme's colours and sizes and which one a choice means, `client/src/settings.rs` keeps the choice and has October's and December's themes, and `app/src/look.rs` puts them on the window and follows the system. Choosing one in Settings isn't there yet.

Needs: `utils/android.js`

Verify: `npx vitest run src/utils/theme.test.js src/utils/themeTokens.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `string` |  | missing | by hand |
| listens | `visibilitychange` on document |  | missing | by hand |
| listens | `storage` on window |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| theme > is dark by default | done | unit |
| theme > switches at once and is kept in localStorage only | missing | unit |
| theme > has Ol’ Familiar: its own colours, dark underneath for Bootstrap | missing | unit |
| theme > has Halloween: its own colours, dark underneath for Bootstrap | missing | unit |
| theme > reads the saved choice on start, ignoring anything unknown | done | unit |
| theme > follows the system live when set to match it | missing | unit |
| theme > ignores system changes when a theme is chosen | done | unit |
| theme > follows a change made in another tab | missing | unit |
| theme > has Christmas: its own colours, dark underneath for Bootstrap | missing | unit |
| seasonal themes > switches to Christmas in December and back on 1 January | done | unit |
| seasonal themes > switches when the app is first opened later in the month, and survives a restart | done | unit |
| seasonal themes > keeps a theme chosen after the switch, and doesn’t switch again that month | done | unit |
| seasonal themes > keeps Christmas after the month if it was chosen again by hand | done | unit |
| seasonal themes > leaves a theme already chosen for the season alone afterwards | done | unit |
| seasonal themes > does Halloween in October, and comes back each year | done | unit |
| seasonal themes > goes from Halloween straight to Christmas when November was skipped | done | unit |
| seasonal themes > can be turned off: nothing switches, and turning off puts the usual theme back | done | unit |
| seasonal themes > turning them off leaves a theme chosen since the switch | done | unit |
| themes > every theme has a block of its own | done | unit |
| themes > every theme sets every colour token | done | unit |
| themes > a theme's part (Slack's side) only sets colour tokens | done | unit |
| Puts the theme on the page (at startup, on every change, and when the system's changes). | missing | line 65 |
| The Android app: its status and navigation bars' background and icons. | missing | line 72 |
| The theme chosen in Settings: kept, even over a seasonal one. | done | line 106 |
| Turning them off while a seasonal theme they put on is showing puts back the one before; turning them on in October or December switches at once. | done | line 121 |
| Switches to the season's theme, or back from the last one when its month is over. | done | line 140 |
| Already on it (chosen in Settings): nothing to put back afterwards. | done | line 152 |

### `i18n/worker.js`

**missing** · 25 lines · The service worker's i18n (its build resolves '../i18n' here: vite.config.js 'serviceWorkerI18n'), for the notifications it words (services/pushNotifications.js).

Needs: `i18n/core.js`

Verify: `npx vitest run src/i18n/worker.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the service worker's i18n > has British English straight away, without awaiting anything | missing | unit |
| the service worker's i18n > awaits nothing (a top-level await would stop the service worker from starting) | missing | unit |

### `utils/nativeContextMenu.js`

**missing** · 27 lines · The browser's own right-click menu is off across the app: ours replace it everywhere (text boxes, selected text, links and pictures: PageMenus; channels, guilds, conversations, messages...: their own).

Verify: `npx vitest run src/utils/nativeContextMenu.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `contextmenu` on win |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| the browser right-click menu > is replaced everywhere, text boxes and links included, unless Shift is held | missing | unit |
| the browser right-click menu > is kept in a phone's text boxes, for its own selection and paste | missing | unit |
| the browser right-click menu > is prevented elsewhere, and left alone where a menu of ours already handled it | missing | unit |
| Turns it off (once, for the page). Listening on the window, it runs after every other listener: a menu of ours that already handled the event (it called preventDefault) is left… | missing | line 17 |

## Phase 2: Encryption, message formats, the API client

How messages are written, encrypted, stored on the device and sent to the API. The keys are non-extractable WebCrypto keys, which Rust can only use through the browser. Needs phase 1.

### `utils/presence.js`

**partial** · 112 lines · Everyone's online status: 'online' (active on a computer), 'mobile' (active only on a phone), 'idle' (connected, not active) or 'offline'.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/offlineMode.js`

Verify: no test of its own; through `src/components/Dm.test.jsx`, `src/components/DmSidebar.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| user id (string) -> status, for everyone not offline | partial | line 12 |
| user id -> unix seconds, from live offline events | partial | line 13 |
| Offline mode: the saved lists' statuses are old news, so nobody shows as online. | partial | line 57 |
| "Last seen 5 minutes ago" (null when never seen since this was recorded). | missing | line 73 |
| An Android phone or tablet (a browser there, or the Android app). | missing | line 88 |
| iPhones and iPads (iPadOS Safari says it's a Mac; a Mac has no touch screen). | missing | line 95 |
| Whether this device is a phone or tablet (not the chosen layout: someone on a computer using the mobile layout is still on a computer). | missing | line 99 |
| Chromium on Android tablets reports mobile: false. | missing | line 105 |
| iPadOS Safari says it's a Mac; a Mac has no touch screen. | missing | line 109 |

### `utils/activities.js`

**partial** · 106 lines · What people are doing (Rich Presence: "Playing Hades", a bot's "Watching 3 guilds"), from the server (server/activities.js): a snapshot each time this device (re)connects, then changes ('user\_activities').

Needs: `i18n/index.js`, `utils/server.js`

Verify: no test of its own; through `src/components/Activities.test.jsx`, `src/utils/ws-client.test.js`; on screen through `node e2e/richpresence.mjs`, `node e2e/voicestream.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The text the player chose for the short line under names instead of "Listening to &lt;name>" ('statusShows', Feishin's artists: just "Butthole Surfers"), or null to use the usual… | missing | line 68 |
| "12:34 elapsed" / "3:00 left" (as Discord), or null without times. | missing | line 94 |

### `utils/profiles.js`

**partial** · 110 lines · Everyone's profile (display name, custom status, bio, picture; see server/profiles.js), by user id, so any name drawn anywhere is the person's current display name.

Verify: `npx vitest run src/utils/profiles.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| profiles > shows the display name, else the username, else the fallback | partial | unit |
| profiles > keeps fields a later list leaves out, and the newest wins over an object passed in | partial | unit |
| Called once the server config (with the object store's address) has loaded, which may be after pictures were drawn (the config is asked again until it comes, see App): those… | missing | line 19 |
| User 'id''s profile picture URL (server/avatars.js: a new name for every picture, so it's never stale), or null when they have none (draw the default one). | missing | line 29 |
| Takes users ([{ id, username, display\_name?, ... }]); fields they don't have are kept. | partial | line 42 |
| The same for a user object ({ id, username, display\_name? }); the store's current profile wins over what the object came with (it may be older). | missing | line 73 |
| Whether 'user''s account has been deleted (its chats can be read, not answered). | missing | line 85 |

### `services/offlineCopy.js`

**missing** · 316 lines · The offline copy (Offline copy, docs/messages.md): what this device has shown of your DMs, group DMs and notes, kept so they can be read without a connection.

Needs: `utils/privacy.js`

Verify: `npx vitest run src/services/offlineCopy.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| offline copy of a chat > gives back what was shown, newest first in pages, without the ciphertext | missing | unit |
| offline copy of a chat > says when the start of the conversation is saved | missing | unit |
| offline copy of a chat > is null for a chat never saved | missing | unit |
| offline copy of a chat > skips messages still being sent | missing | unit |
| offline copy of a chat > follows edits and deletes in what the chat shows | missing | unit |
| offline copy of a chat > keeps older parts saved before, and drops what was deleted since in the part shown | missing | unit |
| offline copy of a chat > never passes over a gap: offline, only the newest run shows | missing | unit |
| offline copy of a chat > drops older parts the server says changed | missing | unit |
| offline copy of a chat > drops older parts edited since | missing | unit |
| offline copy of a chat > keeps nothing with the setting off | missing | unit |
| offline copy of a chat > keeps lists per account | missing | unit |
| offline copy of a chat > counts its size and forgets everything when cleared | missing | unit |
| offline copy of a chat > stores no message in the clear | missing | unit |
| Older parts of a chat are checked in ranges of this many messages. | missing | line 29 |
| Fields only the live chat needs (ciphertext the hooks already opened). | missing | line 33 |
| An empty database of that name (something opened it without making the stores): made again properly. | missing | line 49 |
| Another tab clearing the copy: let it, and open again next time. | missing | line 57 |
| Runs 'fn(stores)' in one transaction over 'names'; resolves with 'fn''s return value's 'result' (a request) or the value itself, once the transaction completes. | missing | line 69 |
| Saves a chat as its hook shows it: 'messages' (in order; pending ones are skipped) are every message from the oldest shown to now, and 'complete' says they reach the start of the… | missing | line 151 |
| Runs from 'from' on are replaced; one reaching it (ids overlapping what's shown, so nothing lies between) joins the new one. | missing | line 175 |
| The chat's newest saved messages before id 'before' (null: the newest), at most 'limit', oldest first, from its newest run only. -> { messages, hasMore (older ones saved),… | missing | line 192 |
| a record that doesn't open (damaged): left out | missing | line 218 |
| Checks the parts of the chat saved before id 'below' (what the open chat already shows is up to date) against the server: 'fetchRanges([[from, to]])' -> [{ rows, edited }] (the… | missing | line 224 |
| Ranges of up to CHECK\_ROWS saved messages, never across a run's end. | missing | line 242 |
| Measuring mustn't make the database again (opening one creates it). | missing | line 285 |

### `utils/api.js`

**missing** · 107 lines · The saved login (utils/loginToken.js), unless the request already says which one ('login': logout's last requests carry the login being logged out: sent late, after logging in again, they'd otherwise end the new session; the server refuses them, 409, if the cookie is a newer login's).

Needs: `utils/offlineMode.js`, `utils/server.js`, `utils/androidApi.js`, `utils/loginToken.js`, `services/offlineCopy.js`, `utils/connection.js`, `utils/errors.js`

Verify: `npx vitest run src/utils/api.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| api token renewal > stores a renewed token | missing | unit |
| api token renewal > leaves the token alone without one | missing | unit |
| api token renewal > does not bring a token back after logging out | missing | unit |
| api token renewal > ignores a renewal of a different login | missing | unit |
| the login cookie > names the session and sends the cookie, with no Authorization | missing | unit |
| the login cookie > logged out, asks for the cookie when logging in | missing | unit |
| the login cookie > a 409 login\_changed reloads onto the newer login another tab saved, only then | missing | unit |
| api login token > sends the saved token | missing | unit |
| api login token > keeps a token the request names | missing | unit |
| api and the offline copy > saves the lists' answers for the account, and gives them back offline only | missing | unit |
| api and the offline copy > never stands in for a server that refuses | missing | unit |
| api and the offline copy > starts offline mode from the first /profile, and 'never' always asks the server | missing | unit |
| api and the offline copy > keeps only the lists, never another account's or after logging out | missing | unit |
| The Android app makes the requests itself, with the login it keeps (utils/androidApi.js). | missing | line 12 |
| The server sends a new login token once the current one is a day old (server/auth.js), so a session lasts as long as the app is used. | missing | line 35 |
| (A login in the cookie is renewed in the cookie: nothing for the page to do.) A 409 'login\_changed' says another login replaced this page's: if the device has another one saved,… | missing | line 49 |
| The offline copy's lists (services/offlineCopy.js): these GETs' answers are saved, for the account the request was sent as, and given back when the server can't be reached, in… | missing | line 67 |
| Not after a logout (the copy is gone) or once someone else has logged in. | missing | line 89 |

### `voice/noise/gate.js`

**done** · 74 lines · The microphone's gate (Settings → Voice & video, Input sensitivity), like Discord's: silence between words, so typing, clicks and breathing while you aren't talking aren't sent.

Native: `sound/src/gate.rs` (its tests, and `vectors/sound.mjs`).

Verify: no test of its own; through `src/voice/audioSettings.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The frames still to go out, oldest first, and whether each opens the gate. | done | line 25 |
| Takes this frame (with its speech probability, 0–1, and loudness in dB) and returns the one from LOOKAHEAD\_FRAMES before it, gated. | done | line 47 |
| A frame of speech opens the gate for itself and the frame before it (the one going out now, when it opens on its second frame of speech). | done | line 52 |

### `voice/deviceStreamSound.js`

**done** · 36 lines · A screen share's sound in the desktop app on Linux (soundFrom 'device'): the app makes a virtual microphone carrying every other program's sound (electron/streamSound.js) and the page records it like a microphone, then publishes it as the share's sound.

Native: `Others` in `voicaw-sound` (`sound/src/others.rs`, `wasapi.rs`), `app/src/calling/screen.rs`. `cargo test -p voicaw-sound`, `node native/compare/screen.mjs`. It's recorded without a microphone in between, so there's none to look for or to leave out of the microphones; on PulseAudio too, which today's can't.

Verify: `npx vitest run src/voice/deviceStreamSound.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the desktop app\'s stream sound on Linux > records the app's microphone once the browser lists it, untouched | n/a (browser) | unit |
| the desktop app\'s stream sound on Linux > gives up if it never appears | n/a (browser) | unit |
| the desktop app\'s stream sound on Linux > is no microphone to choose | done | unit |
| Its sound, untouched (no echo cancellation, noise suppression or gain: it's not a voice). | done | line 10 |
| The microphone named 'label', recorded: a MediaStreamTrack. | n/a (browser) | line 20 |

### `voice/audioSettings.js`

**partial** · 204 lines · Voice settings on this device (Settings → Voice & video, localStorage 'audioSettings'): which microphone and speakers, their volumes, what's done to the microphone (echo cancellation and automatic gain by the browser; noise suppression; the gate's input sensitivity, see noise/gate.js; or push to talk instead, see pushToTalk.js), and whether and how loud soundboard and join sounds play. voiceClient.js applies them to…

Native: `client/src/voice.rs`, `app/src/calling/microphone.rs`; `Settings`, `Sound::devices` in `native/sound`; no page in Settings yet (E5).

Needs: `i18n/index.js`, `utils/presence.js`, `voice/noise/gate.js`, `voice/pushToTalkKeys.js`, `voice/deviceStreamSound.js`

Verify: `npx vitest run src/voice/audioSettings.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `devicechange` on devices |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| voice settings (audioSettings.js) > keeps only sensible values | done | unit |
| voice settings (audioSettings.js) > starts soundboard and join sounds at 20%, keeping a volume someone chose | done | unit |
| voice settings (audioSettings.js) > keeps push to talk to its modes, known keys and up to 2 s of delay | done | unit |
| voice settings (audioSettings.js) > opens the gate wide with push to talk (the key decides) | done | unit |
| voice settings (audioSettings.js) > turns noise suppression saved as on/off into Standard/Off | n/a (never saved so here) | unit |
| voice settings (audioSettings.js) > turns into microphone options, with the browser suppressing noise only when chosen | done | unit |
| voice settings (audioSettings.js) > gives the gate's options | done | unit |
| voice settings (audioSettings.js) > saves, tells listeners what changed, and moves live gains | done | unit |
| voice settings (audioSettings.js) > knows when the microphone has to be captured again | n/a (only for another microphone; the rest changes as it goes) | unit |
| devices (audioSettings.js) > lists the devices, leaving the default entry out but keeping its name | done | unit |
| devices (audioSettings.js) > leaves out the placeholders browsers list before the microphone is allowed | n/a | unit |
| devices (audioSettings.js) > always uses the default microphone on a phone, even one chosen before | n/a | unit |
| microphone level (micTest.js) > is 0 for silence and 1 at full scale | missing | unit |
| 0–2: a gain on the microphone, before it's sent | done | line 21 |
| Push to talk (pushToTalk.js): the microphone is only sent while a key or mouse button (pushToTalkKeys.js) is held, and for 'pushToTalkDelay' ms after it's let go. | done | line 28 |
| Soundboards (voice/soundboard.js): the guild's sounds others play, and the join sounds played when someone joins, each heard or not and at its own volume (0–1). | done | line 33 |
| Noise suppression: Standard is RNNoise (noise/rnnoise.js), Strong DeepFilterNet (noise/deepFilterWorklet.js, a big download, computers only), Browser the browser's own (with… | done | line 41 |
| Voice activity: sent whenever the gate's open. | done | line 47 |
| Saved before the modes, it was on (now Standard) or off. | n/a (never saved so here) | line 54 |
| The microphone as LiveKit (and getUserMedia) take it. | done | line 122 |
| Whether the processing changed: the microphone has to be captured again (and the chain rebuilt) for that. | n/a (it changes as it goes) | line 136 |
| The gate's options (noise/gate.js). With push to talk the key decides instead: always open. | done | line 142 |
| Phones and tablets always use their default microphone (the system switches it to a headset by itself), so there's nothing to choose, and one chosen before is ignored. | n/a (phone) | line 150 |
| Can this browser choose where sound plays? | n/a (browser) | line 154 |
| The microphones and speakers, as { inputs, outputs: [{ id, label }], labelled, defaults }. | missing | line 171 |

### `utils/commandOptions.js`

**done** · 158 lines · Bots' slash commands in the message box (CommandSuggestions, CommandComposer; server/commands.js for their shape).

Needs: `i18n/index.js`, `utils/errors.js`

Verify: `npx vitest run src/utils/commandOptions.test.js`

Native: `client/src/commands.rs`. `node native/compare/commands.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| groupCommandsByBot > makes one section per bot, bots in the order of their best match | done | unit |
| groupCommandsByBot > keeps every match when there is no limit | done | unit |
| groupCommandsByBot > keeps subcommands under their bot | done | unit |
| channelTypeAllowed > offers text and voice channels by default, and list and document channels only when asked for | done | unit |
| Discord's channel types for our channels, for channel options' and selects' 'channel\_types' (server/discord.js CHANNEL\_TYPES). | done | line 132 |
| The message an interaction failed with: the bot not answering in time gets its own words. | done | line 153 |

### `utils/botComponents.js`

**done** · 130 lines · Bots' message components and interaction replies, drawn by MessageComponents (see server/components.js and server/interactions.js, docs/bots.md).

Needs: `i18n/index.js`, `utils/commandOptions.js`

Native: `client/src/bots.rs`, `app/src/messages/parts.rs`. `node native/compare/buttons.mjs`.

Verify: no test of its own; through `src/components/BotModal.test.jsx`, `src/components/InteractionNotes.test.jsx`; on screen through `node e2e/components.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Ephemeral messages (only the person who used the command sees them) have ids from here up (server/interactions.js): never a stored message's. | done | line 19 |
| Channel selects: text, voice and threads, or as 'channel\_types' says (list and document channels only then). | done | line 53 |

### `services/encryptionService.js`

**missing** · 594 lines · End-to-end encryption primitives (WebCrypto only).

Verify: `npx vitest run src/services/encryptionService.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| user keys > generates an identity key that signs the encryption key | missing | unit |
| user keys > rejects an encryption key signed by someone else, or swapped in | missing | unit |
| key backup > round-trips the keys with the same exportKey | missing | unit |
| key backup > cannot be opened with another exportKey (wrong password) or if tampered with | missing | unit |
| key backup > accepts OPAQUE-style base64url export keys | missing | unit |
| direct messages > both people derive the same conversation key | missing | unit |
| direct messages > binds sender and recipient: a message cannot be passed off as from the other person | missing | unit |
| direct messages > a third party derives a different key and cannot decrypt | missing | unit |
| direct messages > notes: only your own key pair opens them, and their key is no DM key | missing | unit |
| direct messages > rejects unversioned or unknown formats | missing | unit |
| direct messages > decrypts pages including replies in either direction | missing | unit |
| message headers (v2 DMs) > carry a random id, the time, the reply and the edited message, inside the encryption | missing | unit |
| message headers (v2 DMs) > show when the server moves a message, points a reply elsewhere, or passes one off as an edit | missing | unit |
| message headers (v2 DMs) > mark the same message delivered twice | missing | unit |
| reactions > round-trips between the two people, always at the same length | missing | unit |
| reactions > can't be moved to another message or re-attributed | missing | unit |
| reactions > rejects empty or oversized reactions | missing | unit |
| reactions > are decrypted with their messages | missing | unit |
| call keys > reach the other person, and only for that call and those roles | missing | unit |
| call keys > are different every call | missing | unit |
| New keys for a new account. 'public' is published; 'private' only ever leaves the device inside the encrypted key backup. | missing | line 68 |
| True if 'encryptionKey' really was signed by 'identityKey'. | missing | line 90 |
| Encrypts the user's keys for storage on the server. | missing | line 148 |
| Throws if the backup can't be decrypted with this exportKey (wrong password / tampered). | missing | line 154 |
| A recovery code is 25 random Crockford base32 characters (125 bits), shown in groups of five. | missing | line 161 |
| The code in its canonical form (no dashes or spaces, upper case, O read as 0 and I/L as 1), or null if it can't be a recovery code. | missing | line 175 |
| Throws if the backup can't be decrypted with this code. | missing | line 208 |
| The key for your notes (a DM to yourself): ECDH between your own private and public encryption keys, so only your key pair can open them. | missing | line 221 |
| Both people in a DM share one key, so the sender and recipient are bound into every message (AES-GCM additional data): the server can't make a message look like it came from the… | missing | line 242 |
| A message's text (DMs 'v2.', group messages 'v3.' in groupCrypto.js) starts with a header the sender writes, inside the encryption: one line of JSON '{ id, at, r, e }', then "\n"… | missing | line 275 |
| How far a header's time may be from the server's, either way (clocks drift; an unsent message is encrypted again when it's retried). | missing | line 285 |
| Whether a message's header ('sent'; null for an older envelope, which has none) doesn't fit the row it came in: 'row' { id, parent\_message\_id, edited, timestamp, edited\_at }. | missing | line 310 |
| Marks rows (decrypted, with 'sent\_id' from their header) whose header id another row already has ('seen': ids from rows already shown, Map id -> row id): the same message… | missing | line 321 |
| A DM's text and header: { text, sent } ('sent' null for a "v1." message, from before headers). | missing | line 348 |
| Every reaction is padded to this many bytes before encryption, so the server can't tell 👍 from 👨‍👩‍👧, a custom emoji, a poll vote or an answer added to a poll (the longest,… | missing | line 370 |
| Binds a reaction to its message, the person reacting and the conversation, so the server can't move it to another message or make it look like the other person's. | missing | line 376 |
| A DM call's media key: 32 random bytes, made by the caller. | missing | line 417 |
| Your spellcheck dictionary (spellcheck/personalDictionary.js) is encrypted like notes: with a key your own key pair derives, under its own purpose, so it's never a notes or DM key. | missing | line 440 |
| Padded to steps of this many bytes, so its size only says roughly how many words it holds; the server takes envelopes up to a little over the largest (server/dictionary.js). | missing | line 450 |
| Always padded to exactly this many bytes, so the server can't tell how many emoji it holds (server/emojiUsage.js takes a little over its envelope). | missing | line 483 |
| Its poll's votes, bound to the poll (the parent), not this row. | missing | line 583 |

### `services/keyStore.js`

**missing** · 97 lines · This device's copy of the logged-in user's keys, in IndexedDB.

Needs: `services/encryptionService.js`

Verify: `npx vitest run src/services/keyStore.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| keyStore > has nothing before login | missing | unit |
| keyStore > stores non-extractable private keys that still work, plus own public keys | missing | unit |
| keyStore > clears everything on logout, including the old scheme's leftovers | missing | unit |
| ECDH private key for DMs, or null if this device isn't logged in. | missing | line 75 |

### `services/groupService.js`

**missing** · 96 lines · The group DM API (server/routes/groupDms.js).

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/DmMenu.test.jsx`, `src/hooks/useGroupList.test.js`; on screen through `node e2e/notes.mjs`, `node e2e/friends.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Returns the oldest message that was unread until now (null if none: where the "New" divider goes). | missing | line 79 |

### `services/contactKeys.js`

**missing** · 103 lines · What this device knows about other users' keys ("trust on first use").

Needs: `utils/server.js`, `services/encryptionService.js`

Verify: `npx vitest run src/services/contactKeys.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| contact keys (trust on first use) > trusts and remembers a contact the first time | missing | unit |
| contact keys (trust on first use) > blocks when the server later presents a different identity key | missing | unit |
| contact keys (trust on first use) > never uses keys whose signature does not check out | missing | unit |
| contact keys (trust on first use) > lets the user accept a changed key (unverified) | missing | unit |
| contact keys (trust on first use) > remembers verification | missing | unit |
| contact keys (trust on first use) > keeps separate trust per logged-in account on the same device | missing | unit |
| contact keys (trust on first use) > keeps separate trust per server | missing | unit |
| Checks the keys the server gave us for 'contact'. | missing | line 61 |
| The user accepts a contact's new identity key (after a 'changed' warning). | missing | line 90 |
| After comparing safety numbers (or to undo that). | missing | line 97 |

### `services/groupCrypto.js`

**missing** · 485 lines · Group DM cryptography (see docs/group-dms.md): - The membership log: every change is a record (JSON, fixed field order) that its author signs with their identity key, naming the previous entry's hash. verifyGroupLog replays it with the rules (anyone adds, the owner removes, you leave yourself), so the server can't add or drop members unnoticed. - Epoch keys: 32 random bytes per key period, wrapped for each member…

Needs: `services/encryptionService.js`

Verify: `npx vitest run src/services/groupCrypto.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| verifyGroupLog > replays a valid log | missing | unit |
| verifyGroupLog > rejects a change signed by someone else | missing | unit |
| verifyGroupLog > rejects a removal by anyone but the owner, and a member added by an outsider | missing | unit |
| verifyGroupLog > rejects dropped, reordered or edited entries | missing | unit |
| verifyGroupLog > never lets the owner come back after leaving | missing | unit |
| epoch keys > open only for that member, epoch and creator | missing | unit |
| signed messages > open with the sender's key, and only theirs | missing | unit |
| signed messages > catch a member posting as someone else | missing | unit |
| signed messages > catch a reply moved to another message, and an edit moved to another message | missing | unit |
| signed messages > put a header in v3 messages, signed with the rest, and still read v2 | missing | unit |
| signed messages > still read messages from before signing, as unsigned | missing | unit |
| signed messages > sign reactions too, at a fixed size | missing | unit |
| signed call keys > open only with the caller's signature, and only for that call | missing | unit |
| group names > signs the name by its renamer, seals it per epoch, and keeps the signature when sealed again | missing | unit |
| group names > gives every name the same size (as the server checks), and cleans it | missing | unit |
| group names > names the group picture in the signed record, which opens only with its key, group and id | missing | unit |
| Replays the log (entries [{ seq, record, signature }], in order) for group 'groupId', checking every rule, signature and hash. | missing | line 84 |
| What a message's signature covers besides its text: the group, epoch, sender, the message it replies to, and for an edit the message edited (so an edit can't be moved to another… | missing | line 221 |
| Signed text in a 'v2.' envelope, encrypted with the epoch key and signed with 'signingKey' (the sender's identity private key): link previews (and messages from before headers). | missing | line 265 |
| A group call's key (32 bytes), encrypted with the epoch key and signed by the caller, so a member working with the server can't start a call in someone else's name. | missing | line 315 |
| The name is a record the renamer signs with their identity key: JSON '{ v, group, version, renamer, name, initial, at, picture, change }' ('version' counts renames from 1;… | missing | line 335 |
| Opens an encrypted name and checks it: for this group, signed by its renamer ('identityKeyOf(userId)': their identity key from the group's checked log). -> { name, version,… | missing | line 401 |
| Whether a name record (openGroupName's) is from someone in the group now ('memberIds': a Set or array of ids). | missing | line 438 |
| A picture is encrypted with its own random key (32 bytes), bound to the group and the picture's id: "v1." + base64(IV \|\| AES-GCM(the image)). | missing | line 449 |
| The image's bytes, from the server's 'data' and the name record's 'picture'. | missing | line 473 |

### `services/groupCache.js`

**missing** · 96 lines · What this device knows about each group DM after checking it (groupKeys.openGroup), in IndexedDB so the conversation list and the service worker (notifications) can read group names and messages without opening the group again: { userId, epochs: { epoch: CryptoKey }, identityKeys: { userId: key from the checked log }, members: [{ id, name }] (current members, for a title when the group has no name), name: { name,…

Verify: `npx vitest run src/services/groupCache.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| groupCache > keeps epoch keys usable, adds new ones, and keeps the newer name | missing | unit |
| groupCache > is only another account's after logging in as it, and goes when forgotten | missing | unit |
| Saves what openGroup checked: 'keys' (Map epoch -> CryptoKey), 'identityKeys' (Map), 'members' (kept from before if not given), 'name' (or null when it couldn't be read), 'log' ({… | missing | line 50 |
| After a name was read without opening the group (the conversation list). | missing | line 73 |
| (A name saved before pictures existed is saved again, picture included.) | missing | line 77 |

### `services/groupKeys.js`

**missing** · 420 lines · A group DM as this device sees it, with its keys (see groupCrypto.js for the formats): - openGroup fetches it, replays and checks the membership log, checks each person's identity key against the one this device pinned for them (as opening a DM does), opens the epoch keys it was given (only from epochs made by someone who was a member then) and the group's name, and saves what it checked on the device…

Needs: `i18n/index.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/groupService.js`, `services/contactKeys.js`, `services/groupCrypto.js`, `services/groupCache.js`

Verify: `npx vitest run src/services/groupKeys.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| openGroup: a log cut short > refuses a log shorter than one this device has seen (a removal hidden) | missing | unit |
| openGroup: a log cut short > refuses a different log, and takes one that carries on from the one seen | missing | unit |
| openGroup: a log cut short > takes the same log again after the first one, and a longer one after a retry | missing | unit |
| currentEpoch: the epoch to send with > goes by what's bound into each key, not the server's latest\_epoch | missing | unit |
| currentEpoch: the epoch to send with > makes a new epoch for the members there are when there's none since the last change | missing | unit |
| epochStillPrivate > is false once anyone the key was made for has left, and not changed by additions | missing | unit |
| group names > never shows a plaintext name from the server | missing | unit |
| group names > keeps the signed name it has seen when the server leaves it out | missing | unit |
| group names > doesn't show a name signed by someone who has left, sealed under an epoch they still have | missing | unit |
| Whether 'log' (checked) goes on from the one this device saw last ('saved': groupCache's { length, hash }): no shorter, and the same entries up to there. | missing | line 50 |
| The group's log, checked, and going on from the one this device saw last. | missing | line 58 |
| Only current members matter here: former ones' keys are only used to open epochs they made, which encryptionKeyOf checks against the log. | missing | line 79 |
| Someone's current encryption key, only if the identity key the log gives them signed it. | missing | line 96 |
| The epoch made for the group as it is now (after the log's last entry, by someone still in it), from the keys this device opened, or null. | missing | line 135 |
| Whether epoch 'epoch''s key is still only the members': everyone it was made for (the members after its log entry) is in the group now. | missing | line 146 |
| The group's name, checked: { name ('' for none), version, renamerId, initial, signed } (the newest this device has seen: an older one from the server is ignored); null if it can't… | missing | line 155 |
| What a new epoch carries: the current name for the server's version of it, or null for a group whose name isn't encrypted yet. | missing | line 183 |
| Every current member's copy of a fresh epoch key (by me), for the membership after log entry 'logSeq', carrying the group's 'name' (nameToCarry's). -> { body (for the server), key… | missing | line 191 |
| The epoch to send with now: { epoch, key, group } (group: the openGroup result it came from). | missing | line 219 |
| (The server's latest is only a hint for the number: it refuses a wrong one.) | missing | line 227 |
| Someone else made it first, or the members changed again: look again. | missing | line 240 |
| A contact's row with keys this device trusts (pinned, as for a DM). | missing | line 252 |
| The first name ('' for none) is version 1, not shown as a rename. | missing | line 282 |
| Adds 'user' (a row with public keys), removes them (the owner), or leaves ('type: 'leave'', no user). | missing | line 289 |
| A new version of the group's name record (any member), signed by me and encrypted with the current epoch (made first if the members changed, so nobody who's left reads it):… | missing | line 330 |
| Encrypted once: a retry names the same picture. | missing | line 337 |
| A name that isn't trusted (readName) isn't carried over under my signature: a rename drops its picture, a new picture its name. | missing | line 343 |
| Sets the group's picture ('bytes': the image, already cropped and shrunk) or removes it (null). | missing | line 374 |
| A group's name and picture for the conversation list, from its summary (GET /group-dms): { name ('' when it has none), picture ({ id, key } or null) }, or null when they can't be… | missing | line 379 |
| No encrypted name (or the server left it out): the newest one this device has seen, if any, never a plaintext one from the server. | missing | line 385 |
| Names saved before pictures existed don't say whether there's one. | missing | line 388 |
| Renamed by someone this device hasn't seen in the group yet, say: open it. | missing | line 401 |
| (Also when the renamer isn't among the members saved here: openGroup checks the current log.) | missing | line 404 |
| After a "key changed" warning: trust their new key (like accepting it in a DM). | missing | line 416 |

### `services/opaqueSession.js`

**missing** · 58 lines · Runs one OPAQUE exchange (a login, a sign-up, a password check): 'withOpaque(async (client) => ...)' gives 'client.startLogin(args)' and the rest of opaque.client's functions, each resolving to what OPAQUE returns.

Verify: `npx vitest run src/services/opaqueSession.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| withOpaque > runs the exchange in a module worker of its own, ended once it has finished | missing | unit |
| withOpaque > passes the worker's errors on and still ends it when the exchange fails | missing | unit |
| withOpaque > runs OPAQUE in the page where there are no workers | missing | unit |

### `services/authService.js`

**missing** · 360 lines · Logging in and registering: OPAQUE (the password never leaves the device) plus the encryption keys, which the server keeps only as a backup encrypted with OPAQUE's exportKey (and optionally a second one encrypted with a recovery code).

Needs: `i18n/index.js`, `utils/loginToken.js`, `utils/errors.js`, `utils/api.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/groupService.js`, `services/groupKeys.js`, `services/opaqueSession.js`

Verify: no test of its own; through `src/components/AccountSecuritySettings.test.jsx`, `src/components/DeleteAccountSettings.test.jsx`; on screen through `node e2e/twofactoralert.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The password is what the encryption keys are protected with, so insist on a reasonable length. | missing | line 21 |
| Sends and resolves to the response body; a refusal throws the server's own message (e.g. "Username already exists", or too many attempts), with its 'code' if it has one. | missing | line 32 |
| A request that logs in (or signs up, or recovers an account): sent as logged out, whatever is saved. | missing | line 45 |
| OPAQUE runs in a worker of its own for each exchange (opaqueSession.js), loaded only when logging in, signing up or checking a password. | missing | line 51 |
| Resolves to the user ({ id, username, ... }); throws an Error with a message to show. | missing | line 54 |
| clientLoginState is this device's secret half of the OPAQUE exchange: never send it. perAttempt: the server keeps this login under its own 'loginId', so someone else starting… | missing | line 64 |
| The exportKey stays in this closure (never sent, never stored) until a code is given. | missing | line 81 |
| The keys are encrypted with OPAQUE's exportKey, which only this password produces. | missing | line 95 |
| The server must publish exactly the public keys in our own backup; otherwise other people would be encrypting to keys that aren't ours. | missing | line 102 |
| A new password's registration record and the keys encrypted for it. | missing | line 137 |
| Creates the account with new keys and a recovery code, with app invite 'invite' (optional, see server/signups.js). | missing | line 154 |
| perAttempt: the server keeps this login under its own 'loginId', so someone else starting logins for the same name meanwhile can't break it. | missing | line 206 |
| Logged in: stores 'code' as the account's recovery code (any old one stops working). | missing | line 231 |
| A new authenticator secret for setting it up: 20 random bytes in base32 (what the apps take), and the otpauth:// link its QR code holds. | missing | line 256 |
| Turns two-factor on with 'secret' (newTwoFactorSecret) once the app's 'code' matches it. | missing | line 276 |
| New backup codes (the old ones stop working). | missing | line 288 |
| Your guilds that stop the account being deleted until they're handed over or deleted. | missing | line 294 |
| Logged in: deletes the account (see server/accounts.js). | missing | line 299 |
| An account still waiting for approval can't be in any (or ask for them). | missing | line 306 |
| A group changed meanwhile: sign again. | missing | line 312 |
| A new code, not stored yet (see saveRecoveryCode): after logging in to an account that has none, it's shown first and only saved once the user says they've kept it. | missing | line 319 |
| Logged out, password forgotten, step 1: checks the recovery code and opens the keys with it, changing nothing. | missing | line 323 |

### `utils/saveFile.js`

**partial** · 95 lines · The Android app's WebView can't save files itself: they go into Downloads (and with 'open' are opened from there), with a notification that opens the file when tapped (a toast if notifications are off, or if it couldn't be opened).

Needs: `i18n/index.js`, `utils/presence.js`, `utils/android.js`

Native: `native/app/src/downloads.rs`, `picture_menu.rs`, `saved.rs`: always asks where to, as the desktop app does

Verify: `npx vitest run src/utils/saveFile.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| triggerDownload > downloads the file everywhere but iOS | done | unit |
| triggerDownload > opens the share sheet for a picture on an iPhone, where Save Image reaches Photos | n/a (phone) | unit |
| triggerDownload > does nothing more when the share sheet is closed | n/a (phone) | unit |
| triggerDownload > downloads after all when the share sheet is refused | n/a (phone) | unit |
| triggerDownload > downloads other files on an iPhone | n/a (phone) | unit |
| openInNewTab > opens a decrypted picture in a tab | missing | unit |
| openInNewTab > downloads a blob that could hold script instead of opening it | missing | unit |
| openInNewTab > opens other addresses with noopener | missing | unit |
| iOS saves a download into Files, and a web page can't reach the photo library: only the share sheet can, so pictures and videos go there (its Save Image / Save Video). | n/a (phone) | line 20 |
| AbortError: closed without saving | n/a (phone) | line 33 |
| What a blob: URL may be opened as in a tab: a page made of it runs in the app's own origin, so only types that can't hold script (pictures, videos, sound). | missing | line 54 |
| Decrypted attachments are blob: URLs, which only resolve in a page from the same origin and browsing-context group, so those can't be opened with noopener. | missing | line 71 |
| Attachments are already blob: URLs. Other images (legacy uploads, external links) are fetched first, since browsers ignore 'download' on cross-origin links; when the server… | missing | line 76 |
| Without a referrer, like other sites' pictures are shown. | missing | line 85 |

### `services/voiceService.js`

**partial** · 34 lines · The voice API (server/routes/voice.js). The audio itself goes to LiveKit (voice/voiceClient.js).

Needs: `utils/api.js`

Native: `client/src/calls/channel.rs`, `client/src/calls/mod.rs`, `client/src/guilds/making.rs` (regions). `node native/compare/voice-channel.mjs`. Moving people comes with a later piece of E3.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`, `src/voice/voiceClient.test.js`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

### `voice/holdMicrophone.js`

**missing** · 62 lines · Android phone browsers keep a page running with the screen off only while it's doing something they treat as a call or as playing: capturing the microphone (Chrome then shows its "using your microphone" notification and keeps the tab going) or playing sound you can hear.

Needs: `utils/presence.js`, `utils/android.js`

Verify: `npx vitest run src/voice/holdMicrophone.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| holdMicrophone > is only for Android phone browsers | missing | unit |
| holdMicrophone > captures once while held and stops it when let go | missing | unit |
| holdMicrophone > never asks for the microphone itself | missing | unit |
| holdMicrophone > stops a capture that arrives after being let go | missing | unit |
| The held capture: { stream (once captured), cancelled }, or null. | missing | line 21 |
| Only once the page may already use the microphone: holding it must never be what asks (someone who joined muted and never unmuted would get the browser's question for nothing). | missing | line 24 |
| a browser that can't say: not held | missing | line 31 |
| Holds the microphone ('audio': getUserMedia's audio constraints) while 'on', else lets it go. | missing | line 35 |

### `services/dmService.js`

**missing** · 87 lines · How many messages each id range ([[from, to]]) of the conversation holds now, and its latest edit: [{ rows, edited }] (for the device's search copy, services/searchIndex.js).

Needs: `utils/api.js`

Verify: `npx vitest run src/services/dmService.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| fetchUsersList > GETs /dms-list and returns the response body | missing | unit |
| fetchMessagesForUser > GETs /dm-messages/:userId with optional query params | missing | unit |
| fetchMessagesForUser > defaults params to an empty object | missing | unit |
| sendMessageToUser > POSTs recipient, content, replyTo and the uploads it shows to /dm-send | missing | unit |
| sendMessageToUser > defaults replyTo to null | missing | unit |
| markMessagesRead > POSTs to /dm-mark-read/:userId | done | unit |
| Returns the oldest message that was unread until now (null if none: where the "New" divider goes). | missing | line 33 |
| A message's earlier versions, still encrypted (server/editHistory.js): { versions: [{ content, written\_at, edited }] (oldest first), edited\_at }. | missing | line 63 |

### `services/callService.js`

**missing** · 32 lines · The DM call API (server/routes/calls.js).

Needs: `utils/api.js`

Verify: no test of its own; through `src/android/notifyPage.test.js`, `src/voice/callClient.test.js`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

### `utils/pollMarkup.js`

**partial** · 360 lines · A poll is a message whose whole text is 'poll:v1:' + JSON: { "q": question, "multi": false, "o": [{ "id": "k3j2h4g5", "t": "Answer", "e": "🍕" }, ...] } ('e', optional: the answer's emoji, Unicode or a custom '&lt;:name:id>'), plus 'd': how long it runs, in seconds from the message's (server) timestamp, and 'x' once its author ends it early (unix s).

Needs: `i18n/index.js`

Native: `client/src/chat/poll.rs`, `polling.rs`; vectors `native/vectors/polling.mjs`. Not yet: moderators (guilds).

Verify: `npx vitest run src/utils/pollMarkup.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| poll markup > round-trips, and rejects anything malformed | partial | unit |
| poll markup > summarises as its question and hides votes from reaction chips | partial | unit |
| poll markup > gives edited answers new ids (dropping their votes) and keeps the kind | partial | unit |
| voting > counts only the latest vote per person in a single-choice poll | partial | unit |
| voting > counts every answer in a multiple-choice poll | partial | unit |
| voting > sets your votes to exactly your choice, and clears stale ones | partial | unit |
| duration > closes after its duration from the message time, or when its author ends it | partial | unit |
| duration > doesn't count votes made after the end | partial | unit |
| duration > says how long is left | partial | unit |
| result > gives the winner and its share of the voters, a draw, or nobody | partial | unit |
| result > only fits a row posted once the poll had closed | partial | unit |
| result > gives a shown row's poll: readable, and fitting the row | partial | unit |
| open polls > round-trips as open, and an edit keeps it so | partial | unit |
| open polls > only reads answers made exactly as the app makes them | partial | unit |
| open polls > adds answers in the order the server got them, without repeats, other rounds or late ones | partial | unit |
| open polls > stops at MAX\_POLL\_OPTIONS answers | partial | unit |
| open polls > says why an answer can't be added | partial | unit |
| open polls > drops answers its author removed, but nobody else's removals | partial | unit |
| open polls > lets its creator, the author or a moderator remove one others haven't voted for | partial | unit |
| open polls > drops every vote and added answer when the question changes | partial | unit |
| hidden results > round-trips, through an early end too | partial | unit |
| hidden results > starts again when an answer changes or goes, but not when one is added or they move | partial | unit |
| hidden results > lets an added answer go only while nobody else has voted, so refusing doesn't say for what | partial | unit |
| How long a poll can run (Discord's choices); 24 hours unless picked. | partial | line 39 |
| An answer's emoji if it looks like one (a short string without spaces), else null. | partial | line 55 |
| The poll in a message's text, or null when it isn't one (or is malformed). | partial | line 82 |
| When a poll sent at 'sentAt' (unix s, the message's timestamp) closes (unix s), or null if it never does: its duration, or earlier if its author ended it. | partial | line 113 |
| Ended early by its author counts at once, whatever this device's clock says. | partial | line 121 |
| Whether an edit to 'question' and 'options' drops every vote and added answer: a new question does, and with hidden results so does changing or removing any answer (if only that… | partial | line 147 |
| The poll after an edit: options keep their id only if their text and emoji are unchanged (so votes on an edited option are dropped); new ones get a new id. | partial | line 156 |
| For telling duplicates apart: answers differing only in case are the same. | partial | line 197 |
| The poll with the answers people added (an open poll; others as they are). | partial | line 223 |
| Why answer 'text' can't be added to 'poll' (pollWithAnswers'), or null if it can. | partial | line 260 |
| Whether 'userId' may remove the added answer 'option' from 'poll' (pollWithAnswers'): its creator, the poll's author ('authorId') or, in a guild, a moderator ('canModerate'; not… | partial | line 270 |
| Who voted for what: { voters: { optionId: [userId] }, total (people who voted), cast (votes cast: in a multiple-choice poll one person can cast several, so shares are of this) }. | partial | line 282 |
| What voting for exactly 'optionIds' (your whole choice; [] takes your vote back) does with 'userId''s votes: { remove: [reaction], add: [optionId] }. | partial | line 309 |
| Answers you added before the question changed are gone for good. | partial | line 318 |
| A closed poll's result, for its "poll ended" row: { cast (votes cast), winners ([option]; several in a draw, none if nobody voted), votes (each winner's), share (% of the votes… | partial | line 336 |
| Whether a "poll ended" row posted at 'postedAt' fits its poll (sent at 'sentAt'): its author ended it, or its time was up by then (give or take a minute). | partial | line 346 |
| The poll a "poll ended" row ('system' 'poll\_end') is about, if the row is shown: its poll ('parent\_plaintext') can be read here and the row fits it (pollEndFits). | partial | line 354 |

### `utils/forwardMarkup.js`

**partial** · 53 lines · A forwarded message (as Discord's forwards): its whole text is 'fwd:v1:' + a JSON header on the first line, then the original message's text exactly as it was: fwd:v1:{"t":1730000000} look at this ![photo.jpg](https://…/uploads/&lt;uuid>.bin#v=2&k=…) 't' is when the original was sent (unix s).

Needs: `utils/botComponents.js`, `utils/pollMarkup.js`

Verify: `npx vitest run src/utils/forwardMarkup.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| forwardMarkup > keeps the original text as it was, after a header line | partial | unit |
| forwardMarkup > isn't fooled by other text | partial | unit |
| forwardMarkup > forwards what can be, and a forward as its original | partial | unit |
| forwardMarkup > reads as "Forwarded" in plain text, and its mentions never ping | partial | unit |
| What forwarding 'msg' sends ({ content, at }), or null when it can't be forwarded: not sent yet (pending, failed), a bot's ephemeral reply or "thinking", a system row, nothing… | partial | line 39 |

### `services/chunkedAttachment.js`

**partial** · 209 lines · Attachments that can be read in parts (v2: videos since 2026-10-01, every file since 2026-10-08): the file is encrypted in CHUNK\_SIZE pieces, each its own AES-GCM message, so any byte range can be fetched, checked and decrypted without the rest.

Native: `native/client/src/attachment` (`vectors/crypto.mjs`; `sealing.rs` encrypts, `upload.rs` sends)

Verify: `npx vitest run src/services/chunkedAttachment.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| chunkedAttachment > sizes: one tag per 256 KiB, at least one chunk | done | unit |
| chunkedAttachment > round-trips a file, and its poster | done | unit |
| chunkedAttachment > decrypts any range from just the chunks that cover it | done | unit |
| chunkedAttachment > refuses tampered, reordered or cut-short data | done | unit |
| chunkedAttachment > encrypts a part at a time, the same as all at once | done | unit |
| decryptingStream > decrypts a file arriving in pieces of any size | done | unit |
| decryptingStream > decrypts an empty file | done | unit |
| decryptingStream > refuses tampered, cut-short or overlong data | done | unit |
| A fresh key and base nonce for encrypting 'file' (a File or Blob) a part at a time, so a big file is never in memory whole: { size, count, encrypt(first, last), poster(blob), key,… | missing | line 65 |
| Encrypts 'file' (and its poster, a Blob, if any) with a fresh key, all at once (small files, sent in one request). | missing | line 106 |
| Decrypts the consecutive stored chunks 'first'.. that 'data' holds (as fetched for an encryptedRange). | done | line 138 |
| Decrypts a whole stored file as it arrives: a TransformStream from its bytes (in pieces of any size, e.g. a fetch's body) to its plaintext, a chunk at a time, so saving a big file… | missing | line 166 |
| The whole file at once (downloads, and playing where there's no service worker). | missing | line 203 |

### `services/voiceMessage.js`

**partial** · 227 lines · Voice messages (as Discord's): recorded on the device (MediaRecorder), sent as an ordinary encrypted attachment, its own message, with its length and a waveform in the attachment URL ('vm=1&d=…&wf=…', see attachmentCrypto.js).

Native: `native/client/src/voice_message.rs` (today's own numbers, `vectors/voice.mjs`), `native/sound/src/recording.rs` (always Opus in WebM, with its length). `node native/compare/recording.mjs`.

Needs: `voice/audioSettings.js`, `services/chunkedAttachment.js`

Verify: `npx vitest run src/services/voiceMessage.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `durationchange` on audio |  | missing | by hand |
| listens | `timeupdate` on audio |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| voice messages > records in the first type the browser has | missing | unit |
| voice messages > scales loudness to the loudest, linearly, leaving near-silence flat | partial | unit |
| voice messages > turns the loudness into a fixed-length waveform | partial | unit |
| voice messages > keeps one level per 100 ms of recording when the timer runs late | partial | unit |
| voice messages > draws any number of bars from a waveform | done | unit |
| voice messages > puts the length and waveform in the attachment URL, and reads them back | partial | unit |
| voice messages > doesn't take a malformed waveform | missing | unit |
| voice messages > is a voice message only alone, and says so in previews | missing | unit |
| voice messages > finds the length of a recording whose file doesn't say | partial | unit |
| How often the level is measured while recording. | partial | line 15 |
| What this browser records in, the first it has: Opus in WebM (Chrome, Android, Firefox), Opus in Ogg (Firefox), AAC in MP4 (Safari). | missing | line 20 |
| A recording whose loudest moment is quieter than this (about -36 dB) isn't stretched to the full height: near-silence stays a flat line rather than its noise drawn as speech. | partial | line 33 |
| The loudest of 'values', but never under QUIET\_RMS (a loop: 20 minutes is 12000 levels). | partial | line 37 |
| Loudness measured (RMS, one per LEVEL\_INTERVAL\_MS) as heights 0..1, relative to the loudest (as WhatsApp's and Telegram's waveforms are). | partial | line 44 |
| The loudness measured (RMS, one per LEVEL\_INTERVAL\_MS) as 'length' bytes: each the average (RMS) of its share of the recording (a short one repeats levels instead), relative to… | partial | line 52 |
| A MediaRecorder file from Chrome has no length in it (its &lt;audio> says Infinity, and won't seek): asking for a time past the end makes it read through and find it. | missing | line 105 |
| Starts recording from the microphone (Settings → Voice's, with the browser's echo cancellation, noise suppression and gain: it's a message, not a call). | partial | line 123 |
| The level, from an analyser beside the recorder (the recording isn't touched). | partial | line 155 |
| no waveform, still a recording | missing | line 164 |
| One level per LEVEL\_INTERVAL\_MS of recording, however late the timer ran (a page out of sight gets fewer ticks): the gap takes this level, so the waveform keeps time with the… | partial | line 190 |

### `services/attachmentCrypto.js`

**partial** · 170 lines · Attachments are encrypted client-side with a fresh AES-GCM key per file before upload, so the (public) uploads bucket only ever holds ciphertext.

Native: `native/client/src/attachment` (`address.rs`, `older.rs`, `shown.rs`)

Needs: `services/chunkedAttachment.js`, `services/voiceMessage.js`, `utils/pdf.js`

Verify: `npx vitest run src/services/attachmentCrypto.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| attachmentCrypto > round-trips a file through encrypt/decrypt with the key from the URL | done | unit |
| attachmentCrypto > uses a different key and ciphertext for every upload of the same file | done | unit |
| attachmentCrypto > fails to decrypt with the wrong key or tampered data | done | unit |
| attachmentCrypto > produces URL-safe keys of a fixed length (the composer relies on it for length checks) | done | unit |
| attachmentCrypto > returns null for URLs that are not encrypted attachments | done | unit |
| attachmentCrypto > keeps only types that cannot hold script; the rest are plain files | done | unit |
| attachmentCrypto > defaults a missing type and tolerates a missing size | done | unit |
| attachmentCrypto > encrypts an image's thumbnail under the same key, but so neither passes for the other | done | unit |
| attachmentCrypto > names an image's thumbnail in the fragment, only in the file's folder | done | unit |
| attachmentCrypto > marks spoilers in the fragment, and only when asked | done | unit |
| attachmentCrypto > carries media dimensions when both are known, and ignores bad ones | done | unit |
| attachmentCrypto > builds and reads a streamable video (v2) with its nonce, duration and poster | done | unit |
| attachmentCrypto > carries a PDF's number of pages (pg=), ignoring nonsense | done | unit |
| attachmentCrypto > never lets a poster name point outside the file's folder | done | unit |
| Encrypts 'file' (and its thumbnail, a Blob, if any) with a fresh key, as v1: no longer sent (attachmentUpload.js sends v2), kept for the tests of reading old files. | missing | line 46 |
| An attachment's type is whatever its sender wrote ('t='), and becomes the type of the decrypted blob: URL, which is the app's own origin. | missing | line 100 |
| Whether an address is in this server's file store ('s3Endpoint', from its config; false while that isn't known). | done | line 116 |
| Only a plain name in the same folder: the URL can't point the poster anywhere else. | done | line 154 |

### `utils/attachmentMarkup.js`

**partial** · 119 lines · While composing, attachments live only in the browser and are referenced from the message markdown as '![name](attachment:ID)'.

Native: `native/client/src/chat/files.rs`, `editor/content.rs`, `chat/brief.rs`, `attachment/uploads.rs`.

Needs: `i18n/index.js`, `utils/pollMarkup.js`, `utils/forwardMarkup.js`, `services/attachmentCrypto.js`

Verify: `npx vitest run src/utils/attachmentMarkup.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| attachmentMarkup > builds placeholders, escaping markdown syntax in the file name | partial | unit |
| attachmentMarkup > keeps file names intact as rendered alt text | missing | unit |
| attachmentMarkup > only treats attachment:&lt;positive integer> as a placeholder URL | missing | unit |
| attachmentMarkup > finds the placeholders referenced in text, including escaped names | partial | unit |
| attachmentMarkup > removes just the requested placeholder | partial | unit |
| attachmentMarkup > swaps placeholders for final URLs, keeping alt text and leaving unknown ids alone | partial | unit |
| attachmentMarkup > summarizes embeds so URLs and keys are not shown in previews | missing | unit |
| attachmentMarkup > spaces a summarized attachment from text written against it | missing | unit |
| attachmentMarkup > doesn't give a spoiler away by its name in previews | missing | unit |
| attachmentMarkup > lists the uploads an encrypted message shows, posters included, and nothing else | partial | unit |
| Backslash-escapes what markdown would otherwise interpret inside '![…]' (brackets, emphasis/code/strikethrough markers, entities), so the alt text — which is also the download… | missing | line 17 |
| Whether a message is a voice message: one, alone (services/voiceMessage.js). | missing | line 74 |
| Spaced from text written against it ("📎 image.png Hello", not "📎 image.pngHello"). | missing | line 91 |
| The space between two embeds side by side comes from the first one's 'after'. | missing | line 97 |
| The uploads an encrypted message shows (its attachments, and their videos' posters and images' thumbnails), by their names in the bucket. | missing | line 105 |

### `services/draftStore.js`

**partial** · 74 lines · Unsent messages, by chat id (ChatPane's 'chatId'): what was typed in a conversation's message box, and the files attached to it, come back when you return to it.

Needs: `utils/attachmentMarkup.js`

Verify: `npx vitest run src/services/draftStore.test.js`

Native: `Chat::typed`, `keep_typed`, `files`, `keep_files` (`native/client/src/chat/files.rs`, `chat/conversation.rs`). `node native/compare/writing.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| draftStore > keeps text per conversation | partial | unit |
| draftStore > forgets a draft emptied or left blank | partial | unit |
| draftStore > keeps the placeholders of attachments still there, drops the others' and keeps links | partial | unit |
| draftStore > keeps attachments per conversation until they are taken back | partial | unit |
| draftStore > forgets everything on clearDrafts (logging out), freeing the files | partial | unit |
| chat id -> { drafts, mediaInfo }: useAttachmentDrafts' attachments while it shows another chat. | partial | line 8 |
| The text, without placeholders of attachments that aren't there any more ('keptIds': the draft ids that are). | partial | line 19 |
| Bumped by clearDrafts: attachments from before it (a composer only going away after the logout) aren't kept for the next account. | partial | line 34 |
| Attachment draft ids, unique while the app is open (kept drafts come back beside new ones, in any composer). | partial | line 37 |
| The attachments of a chat being left (useAttachmentDrafts, which opened it in 'since', a draftGeneration()), until it's opened again. | partial | line 49 |

### `services/unsentStore.js`

**partial** · 43 lines · Messages that couldn't be sent, by chat id (ChatPane's 'chatId'): they stay at the end of their chat with Retry and Delete, also after going elsewhere in the app and back (see useUnsentMessages).

Verify: no test of its own; through `src/services/logout.test.js`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

Native: `client/src/chat/unsent.rs`, `app/src/messages/open.rs`. `node native/compare/writing.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| The chat's unsent messages, oldest first (the same array until they change). | partial | line 13 |

### `services/forwardStore.js`

**partial** · 32 lines · Messages waiting to be forwarded, by chat id (ChatPane's 'chatId'): ForwardDialog puts one here and opens that chat, whose message box shows it above the text ("Forwarding a message") until it's sent or taken back.

Native: `Chats::set_onward`, `Chat::onward`. `node native/compare/acting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`, `src/services/logout.test.js`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

### `services/attachmentUpload.js`

**done** · 131 lines · The biggest file anyone may send unless the server says otherwise (/api/config maxUploadBytes, Settings → Admin's File size limit).

Native: `native/client/src/attachment/upload.rs` (its words for what went wrong come with the box)

Needs: `i18n/index.js`, `utils/api.js`, `services/chunkedAttachment.js`, `services/attachmentCrypto.js`, `utils/fileTypeFromName.js`

Verify: `npx vitest run src/services/attachmentUpload.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| uploadAttachment > sends a small file in one request, encrypted in chunks, with its thumbnail | done | unit |
| uploadAttachment > sends a big file in parts that put back together decrypt to it, retrying a failed part | done | unit |
| uploadAttachment > abandons the upload when a part keeps failing | done | unit |
| maxAttachmentBytes > leaves room for the encryption within the limit | done | unit |
| Up to this much ciphertext goes in one request; more goes in parts (the server's PART\_BYTES each), a few at a time, so only those parts are ever in memory. | done | line 10 |
| PUTs 'body' to 'url'; 'onProgress(bytes)' hears how much of it has gone. | done | line 22 |
| Ask for an opaque binary upload so the object's content type doesn't leak what it is. | done | line 41 |
| Encrypts and uploads a big file in parts (the server's multipart routes), each part the ciphertext of a run of whole chunks, PARALLEL\_PARTS at a time. | done | line 49 |
| the other workers stop after their part | done | line 92 |

### `utils/mediaBox.js`

**partial** · 19 lines · Must match the .attachment-media max-width/max-height in dms.css.

Native: `app/src/pictures`

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageFiles.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| When the media's size is known, give it (and its loading placeholder) its final box up front, so the message doesn't change height when the file arrives. | partial | line 5 |
| The same for a video, which always needs a box (its player draws over it): 16:9 until its size is known. | missing | line 13 |
| (Full width: reservedBoxStyle never scales up, so 16×9 itself would be a 16 px box.) | missing | line 16 |

### `services/epub/epubCover.js`

**done** · 42 lines · A book's cover, read on the sender's device when the book is attached (useAttachmentDrafts -> readMediaDimensions), sent encrypted beside it as its thumbnail ('p='), so others see the cover without downloading the book.

Native: `native/client/src/book`, `native/app/src/attaching.rs` (`compare/attaching.mjs`)

Needs: `services/epub/epubPackage.js`, `services/epub/imageType.js`

Verify: `npx vitest run src/services/epub/epubCover.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| book covers > redraws the cover as a small JPEG, of the bytes typed by what they are | done | unit |
| book covers > gives no cover for an SVG one, a missing one, or bytes that are no picture | done | unit |

### `services/pdf/pdfjs.js`

**done** · 86 lines · The one place Mozilla's PDF.js is set up (PDF reader in docs/uploads.md).

Native: `native/pdf` (`pdf/tests/pdf.rs`, `compare/pdf.py`).

Needs: `utils/pdf.js`

Verify: no test of its own; through `src/components/PdfReader.test.jsx`, `src/services/pdf/pdfPreview.test.js`; on screen through `node e2e/pdfreader.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Thrown when a PDF needs a password nobody gave ('code' 'password'). | done | line 31 |
| Opens a PDF from its bytes (an ArrayBuffer or Uint8Array; PDF.js takes it over). | done | line 39 |

### `services/pdf/pdfPreview.js`

**done** · 53 lines · A PDF's first page and its number of pages, worked out on the sender's device when the PDF is attached (useAttachmentDrafts -> readMediaDimensions) and sent beside it: the page as the attachment's thumbnail ('p=', encrypted with the file's key), the count as 'pg=' in its URL.

Native: `native/pdf` opens and draws; `native/app/src/attaching.rs` (`compare/attaching.mjs`)

Needs: `services/pdf/pdfjs.js`

Verify: `npx vitest run src/services/pdf/pdfPreview.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| readPdfPreview > gives a PDF's number of pages and its first page, at most 280×400 | done | unit |
| readPdfPreview > still counts the pages when the first one cannot be drawn | done | unit |
| readPdfPreview > says nothing about a locked, broken or fake PDF | done | unit |
| readPdfPreview > opens a hostile PDF like any other, without running anything in it | done | unit |
| openPdf > asks for the password, says when it was wrong, and opens with the right one | done | unit |
| openPdf > gives up when no password is given | done | unit |

### `utils/mediaReachable.js`

**missing** · 32 lines · Whether a media file's data can be had at all, told from one that can't be played.

Verify: `node e2e/videoerrors.mjs`; through `src/components/VideoPlayer.test.jsx`

### `utils/mediaDimensions.js`

**done** · 198 lines · Images bigger than this aren't decoded when attached, and without a thumbnail are shown as a file to download rather than in the chat (Attachment.jsx).

Native: `native/app/src/attaching.rs` (`compare/attaching.mjs`)

Needs: `utils/pdf.js`, `utils/epub.js`, `utils/mediaBox.js`, `services/epub/epubCover.js`, `services/pdf/pdfPreview.js`

Verify: `npx vitest run src/utils/mediaDimensions.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `error` on el |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| mayBeAnimated > tells a still PNG from an animated one (acTL before the image data) | done | unit |
| mayBeAnimated > says a PNG might be when its image data starts past what's read | done | unit |
| mayBeAnimated > reads a WebP's animation flag | done | unit |
| mayBeAnimated > never reads JPEGs | done | unit |
| makeThumbnail > leaves small images, GIFs and SVGs as they are | done | unit |
| stillType > tells JPEG, PNG and WebP thumbnails apart by their first bytes | done | unit |
| readMediaDimensions > gives a book its cover as the thumbnail, found by type or name, or nothing | done | unit |
| Reads an image or video file's pixel size so its space in the chat can be reserved before it has downloaded. | done | line 9 |
| PDF.js reads the whole file into memory: too much for a phone past this. | done | line 24 |
| Decoding it would take more memory than a phone has; it's sent as a plain file. | done | line 30 |
| Unsupported or corrupt media: the attachment just won't have a reserved size. | done | line 65 |
| The first frame of a loaded &lt;video>, as a JPEG. | done | line 73 |
| Below this share of the file's size, a thumbnail isn't worth a second download. | done | line 116 |
| Still formats a canvas draws faithfully. GIFs, animated PNGs and WebPs would lose their animation (a canvas has only the first frame), SVGs their sharpness; anything else is left… | done | line 118 |
| A smaller copy of a decoded image ('bitmap', already turned the way its EXIF says) for the chat: a JPEG, or a WebP (PNG where the browser can't make WebPs) when it has… | done | line 123 |
| Whether a PNG or WebP might be animated: an APNG has an acTL chunk before its first IDAT, an animated WebP the animation flag in its VP8X header. | done | line 159 |

### `utils/messageSearch.js`

**partial** · 63 lines · Searching DMs, group DMs and notes on the device (services/searchIndex.js): what a message gives search (the same as guild search's server/searchText.js, a test checks they agree) and whether a message matches a search box's parameters (utils/searchQuery.js parseSearch), the way the server's guild search does (routes/guildSearch.js).

Rust: `client/core/src/search.rs`, `json.rs`. The JS file only passes calls on; the page folds non-ASCII letters, on purpose.

Verify: `cargo test -p voicaw-core search`; `npx vitest run src/utils/messageSearch.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| messageSearch > sees a message as guild search's server code does | partial | unit |
| messageSearch > finds what a forward forwards, and has:forward | partial | unit |
| messageSearch > never keeps an attachment key in the words | partial | unit |
| messageSearch > splits words without case or accents | partial | unit |
| messageSearch > matches like the server: prefixes, exact phrases, emoji as written | partial | unit |
| Text as words, as the server's index sees them (FTS5 unicode61, diacritics removed): letters and digits, lower case, without accents. | partial | line 13 |
| A message's text -> the words search sees: no mention ids, attachments by name (never their key-carrying links), GIFs left out, custom emoji by name, a poll's question and… | partial | line 23 |
| The search box's parameters ({ content, author\_id, mentions, has, before\_time, after\_time }) -> a test of one kept message ({ s: sender id, t: time, p: its text, n: indexedWords,… | partial | line 40 |

### `services/searchIndex.js`

**partial** · 332 lines · Searching DMs, group DMs and notes, which only the device can read (Search in encrypted chats, docs/messages.md).

In Rust: indexing a message, matching, scanning a segment. Still JS: IndexedDB, encryption, reading history, what changed, locks.

Needs: `utils/privacy.js`, `utils/messageSearch.js`

Verify: `cargo test -p voicaw-core search`; `npx vitest run src/services/searchIndex.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| searchIndex > finds words by prefix, phrases exactly, newest or oldest first, and counts them all | partial | unit |
| searchIndex > reads the history once, then only what is new | missing | unit |
| searchIndex > drops deleted messages and finds edits made since | missing | unit |
| searchIndex > reads a changed range again when it was the only one, or the newest | missing | unit |
| searchIndex > carries on where an interrupted read stopped | missing | unit |
| searchIndex > skips rows it cannot read but still counts them for changes | missing | unit |
| searchIndex > keeps nothing readable on the disk | missing | unit |
| searchIndex > keeps no copy with the setting off, reading everything each time | missing | unit |
| searchIndex > keeps conversations apart, and forgets them all on clearing | missing | unit |
| searchIndex > filters by author, mention and has: | partial | unit |
| Binds a segment to its place, so one can't be passed off as another. | missing | line 86 |
| One conversation at a time (across tabs too, where the browser can), so two syncs don't write the same ranges. | missing | line 109 |
| Reads the conversation's messages with ids in (low, high) (high: Infinity for the newest), newest first, a page at a time, calling 'onChunk({ from, to, rows, edited, entries })'… | missing | line 127 |
| Brings the device's copy of 'source' up to date: the newest messages, ranges that changed on the server (deleted or edited messages), gaps left by an interrupted read, then older… | missing | line 161 |
| Ranges that changed since they were read. | missing | line 193 |
| Reads the segments of 'conv' in order (newest first if 'desc'), a few at a time, calling 'visit(bytes)' for each (openSegment). | missing | line 223 |
| Collects matches: the total, and the first 'limit' in the order they're visited ('keepLast': the last 'limit', for the oldest first when visiting newest first). | missing | line 246 |
| A stored segment (entries oldest first), newest first if 'desc': only what's kept is parsed. | missing | line 264 |
| Nothing kept: read it all again, newest first, keeping only matches. | missing | line 287 |
| Measuring mustn't make the database again (opening one creates it). | missing | line 309 |

### `utils/guildDisplay.js`

**missing** · 168 lines · "Test Guild" -> "TG", "voicaw" -> "v": what a guild without an icon shows (like Discord).

Needs: `i18n/index.js`, `utils/server.js`, `utils/profiles.js`, `utils/android.js`, `utils/errors.js`

Verify: `npx vitest run src/utils/guildDisplay.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| guildDisplay > makes initials from the first letter of each word | missing | unit |
| guildDisplay > groups channels: uncategorised first, then categories, all in order | missing | unit |
| guildDisplay > opens the remembered channel, else the first text channel | missing | unit |
| guildDisplay > finds the code in an invite link or a bare code | missing | unit |
| guildDisplay > finds the guild and channel in a link to this site's or app.voicaw.com's channel | missing | unit |
| guildDisplay > shares the server's address from an app whose own address only opens inside it | missing | unit |
| guildDisplay > opens links to the app's own pages in place | done | unit |
| Its channels grouped for the sidebar: first those without a category, then each category with its channels, all in order. | missing | line 18 |
| The channel a guild opens on: the last one viewed there (on this device) if it still exists, otherwise the first text channel (then the first list channel). | missing | line 32 |
| Whether this is the web app in a browser, whose own address can be shared (not the desktop app's voicaw://app or the Android app's https://localhost, which only open inside them). | missing | line 58 |
| Whether a link's origin is this app's: the one it shares links from, and app.voicaw.com while on the built-in server (its links still open from a test copy or the dev server). | missing | line 74 |
| The link to a scheduled event (Copy Link on it; opens it over its guild), with 'on' (a date, 'YYYY-MM-DD') one occurrence of a repeating one; without, the series (its next… | missing | line 112 |
| What to tell the user about a failed request (utils/errors.js: the server's reason for its rules, otherwise what happened in words, never axios's own message). | missing | line 134 |
| Online members grouped like Discord: under their highest "display separately" (hoisted) role, the rest under Online; everyone offline under Offline. | missing | line 140 |

### `services/groupPictures.js`

**done** · 22 lines · Group pictures as the page shows them: fetched (encrypted), decrypted with the key from the group's checked name record, and kept as blob URLs for as long as the page is open.

Native: `app/src/group/`, with the pictures of everything else. `node native/compare/groups.mjs`.

Needs: `services/groupService.js`, `services/groupCrypto.js`

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`; on screen through `node e2e/groupcard.mjs`, `node e2e/grouppictures.mjs`

### `services/guildService.js`

**missing** · 693 lines · The guild API (server/routes/guilds.js and guildMessages.js).

Needs: `i18n/index.js`, `utils/api.js`

Verify: `npx vitest run src/services/guildService.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| invite codes in API paths > asks about and accepts an invite code | missing | unit |
| invite codes in API paths > never sends anything else, refusing it as an unknown invite | missing | unit |
| Sets the vanity invite (owner only); null removes it. | missing | line 84 |
| An invite code as the API's path takes it. | missing | line 89 |
| Invite embeds in chats: each code is asked about once per session (an invalid one stays invalid; other failures are asked again next time). | missing | line 104 |
| Whether this session has asked about the code already (so asking again tells the server nothing new). | missing | line 118 |
| Discord's SUPPRESS\_EMBEDS: hides (or, with 'suppress' false, shows again) a message's previews. | missing | line 192 |
| Returns the oldest message that was unread until now (null if none: where the "New" divider goes). | missing | line 206 |
| Moves a channel into 'categoryId' (null: no category), before channel 'beforeId' or at the end of it. | missing | line 216 |
| Moves a category before category 'beforeId', or last. | missing | line 222 |
| Your muted channels: [{ channel\_id, guild\_id, until }] (until: unix s, or null until unmuted). | missing | line 237 |
| Mutes a channel for 'duration' seconds, or until it's unmuted (null). | missing | line 242 |
| Your muted categories: [{ category\_id, guild\_id, until }] (until: unix s, or null until unmuted). | missing | line 251 |
| Mutes a category (every channel in it) for 'duration' seconds, or until it's unmuted (null). | missing | line 256 |
| Your muted guilds: [{ guild\_id, until }] (until: unix s, or null until unmuted). | missing | line 265 |
| Mutes a whole guild for 'duration' seconds, or until it's unmuted (null). | missing | line 270 |
| A page of the guild's audit log (server/auditLog.js; View Audit Log), newest first: { entries, users, webhooks, next }. | missing | line 412 |
| The feed: every document, newest first, without content ('content\_start' instead). | missing | line 487 |
| One event, with your RSVP. A repeating one's 'occurrence' (an original start) or 'on' (a link's date, 'YYYY-MM-DD') adds that 'occurrence' (still to come, cancelled, taken place,… | missing | line 592 |
| Every occurrence of a repeating event, or with 'from' (an original start) that one and those after it: then it resolves to the new event that takes over from there. | missing | line 614 |
| Cancels the event (every occurrence of a repeating one), or with 'from' (an original start) that occurrence and every one after it. | missing | line 628 |
| Your RSVP ('going', 'maybe', 'declined', or null for none) to every occurrence of the event, or with 'occurrence' (an original start) only that one. | missing | line 645 |

### `utils/channelMutes.js`

**partial** · 28 lines · How long a channel can be muted for (Discord's choices): [label, seconds or null (until unmuted)].

Needs: `i18n/index.js`, `utils/dateFormat.js`

Native: `app/src/conversation_menu.rs`. `node native/compare/menu.mjs`. How much a guild tells comes with E3.

Verify: no test of its own; through `src/components/DmMenu.test.jsx`; on screen through `node e2e/mutes.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| When a mute ends, in words: "Muted until 16:37" (another day: with the date). | done | line 15 |

### `emoji/customEmoji.js`

**missing** · 60 lines · Custom (guild) emoji: plain images in the object store at emojis/&lt;id>, written '&lt;:name:id>' in message text.

Native: `client/src/guilds/named.rs`, `app/src/emoji_picker.rs`; checked by `native/compare/mentions.mjs`.

Verify: `npx vitest run src/emoji/customEmoji.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| custom emoji helpers > reads and writes the &lt;:name:id> form | done | unit |
| custom emoji helpers > finds the image by id | done | unit |
| custom emoji helpers > searches by name, best match first | done | unit |
| custom emoji helpers > finds an emoji by name, in rail order when several guilds have one | done | unit |
| custom emoji helpers > names an uploaded file | missing | unit |
| Called once the server config (with the object store's address) has loaded. | missing | line 7 |
| Its image URL ('s3Endpoint' if given, else the one set at start); null before either is known. | done | line 12 |
| The custom emoji called 'name' (the first, in rail order, if several guilds have one). | done | line 52 |

### `utils/groupDisplay.js`

**missing** · 12 lines · A group DM's title: its name, or the other members' names (like Discord).

Needs: `i18n/index.js`, `utils/profiles.js`

Verify: no test of its own; through `src/components/DmSidebar.test.jsx`, `src/components/Sidebar.test.jsx`; on screen through `node e2e/notes.mjs`, `node e2e/friends.mjs`

### `emoji/emojiSheets.js`

**missing** · 73 lines · Sprite sheets of the default emoji for the picker, like Discord's: one image per category with every emoji on a grid, instead of ~1,850 separate SVGs fetched as they scroll into view (which left the picker filling in one emoji at a time on any device that hadn't seen them yet).

Verify: `npx vitest run src/emoji/emojiSheets.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| emoji sprite sheets > has a sheet per category, as the service worker expects | missing | unit |
| emoji sprite sheets > puts every emoji and skin tone the picker can show on a sheet | missing | unit |
| emoji sprite sheets > finds a cell by its place on the sheet | missing | unit |
| emoji sprite sheets > draws a cell from its sheet's class and a background position in percent | missing | unit |
| emoji sprite sheets > serves sheets under a key that changes with the art and data versions | missing | unit |
| Bump when the layout or rendering changes, so devices fetch the new sheets (the cell size is in the key already). | missing | line 12 |
| The emoji-mart categories (a test checks they match the data), each one sheet in the default tone. | missing | line 21 |
| Emoji with skin tones get one more sheet per tone ('tone1'…'tone5'), holding only them. | missing | line 24 |
| An element shows one cell, at whatever size it is: the class 'emoji-sheet-&lt;sheet>' gives the sheet (CSS from 'sheetCss', written once) and 'spritePosition' its inline… | missing | line 58 |

### `emoji/twemojiFile.js`

**missing** · 11 lines · Twemoji file names: code points without leading zeros, joined by "-", dropping FE0F unless the sequence has a zero-width joiner.

Verify: no test of its own; through `src/emoji/emojiIndex.test.js`; on screen through `node e2e/emojisheets.mjs`, `node e2e/emojiusage.mjs`

### `utils/reactions.js`

**partial** · 28 lines · Groups decrypted reactions ([{ id, user\_id, emoji }]) by emoji, in the order each emoji was first used, counting each person once (two devices can race to add the same one).

Needs: `utils/pollMarkup.js`, `emoji/customEmoji.js`

Verify: no test of its own; through `src/components/MessageActionSheet.test.jsx`, `src/components/MessageMenu.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A reaction's name for "…reacted by": a custom emoji's name, or a Unicode emoji's shortcode ('thumbsup', from the emoji index, null until it's loaded or for one it doesn't know). | partial | line 21 |

### `services/historyImport/importService.js`

**missing** · 37 lines · The history import API (server/routes/guildImports.js).

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `services/reportService.js`

**partial** · 32 lines · Reporting (server/routes/reports.js) and the admins' side of it (Settings → Admin → Reports).

Needs: `utils/api.js`

Native: `client/src/reports.rs`. `node native/compare/menu.mjs`. Groups' and guilds' messages come with those, what admins do with E5.

Verify: no test of its own; through `src/components/ReportDialog.test.jsx`; on screen through `node e2e/moderation.mjs`

### `utils/eventRecurrence.js`

**missing** · 288 lines · Repeating events (server/eventRecurrence.js has the rules): the choices the event editor offers for a start time, as Discord does, and what a rule says in words.

Needs: `i18n/index.js`, `utils/dateFormat.js`

Verify: `npx vitest run src/utils/eventRecurrence.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| repeating events > offers Discord's choices for the start day | missing | unit |
| repeating events > doesn't offer weekdays only from a weekend | missing | unit |
| repeating events > names rules, including ones the editor cannot make | missing | unit |
| event links and times > finds the guild and event in a link | missing | unit |
| event links and times > finds the date of a repeating event in a link | missing | unit |
| event links and times > turns date and time inputs into unix seconds and back | missing | unit |
| RSVPs to occurrences > works out an RSVP as the server does | missing | unit |
| RSVPs to occurrences > keeps single answers still to come when the series is sent again, unless it was edited anew | missing | unit |
| RSVPs to occurrences > carries answers over to the event "this and following" made | missing | unit |
| RSVPs to occurrences > knows your answer to any occurrence | missing | unit |
| RSVPs to occurrences > says how many answered | missing | unit |
| Which of repeatChoices a rule is ('none' for null, 'custom' for one the editor can't make, such as a bot's). | missing | line 56 |
| The same kind of repeat for a new start date (the editor keeps "weekly" when the day changes); null if that date doesn't offer it (weekdays on a Saturday). | missing | line 76 |
| ---- Occurrences, for the calendar ---- The server's stepping (server/eventRecurrence.js), on the event's time zone's wall clock, so the calendar puts each occurrence where the… | missing | line 82 |
| The longest a calendar asks about at once (a month's six weeks, and a margin), and how far either side we look for occurrences moved into it. | missing | line 90 |
| Unix ms when 'zone''s clock shows that time (a skipped time an hour later, a repeated one the first). | missing | line 115 |
| When an occurrence of 'event' starting at unix s 'start' ends (null without an end): whole days on for an all-day one (midnight stays midnight across a clock change), else its… | missing | line 186 |
| When 'event' happens, for the starts in [from, to) (unix s, at most MAX\_DAYS apart; callers wanting all-day events that began before 'from' ask from earlier): [{ start, end,… | missing | line 195 |
| a time zone this browser doesn't know | missing | line 217 |
| One occurrence of 'event' (its original start; the current one by default) as an event of its own, for cards and the event's page: its own times, name, description and place,… | missing | line 256 |
| An occurrence that took place (the server's history: like an event, status 'completed') as occurrenceView's: not current, nobody's answer (only how many were interested is kept). | missing | line 285 |

### `utils/eventCalendar.js`

**missing** · 235 lines · The events calendar (events/EventCalendar.jsx): a month's weeks, the guild's events laid on its days (every occurrence of a repeating one, and what took place: the history), and when an event made on a day starts.

Needs: `utils/eventRecurrence.js`

Verify: `npx vitest run src/utils/eventCalendar.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| occurrences of repeating events > keeps the wall-clock time across a clock change | missing | unit |
| occurrences of repeating events > moves, renames and leaves out single occurrences, and stops at until | missing | unit |
| occurrences of repeating events > lays what took place on the calendar, greyed, without doubling one that is still on | missing | unit |
| occurrences of repeating events > follows every other week, the nth weekday and yearly dates | missing | unit |
| occurrences of repeating events > shows a moved occurrence at its new time, and the rule after it | missing | unit |
| occurrences of repeating events > only gives a one-off event in its own window | missing | unit |
| the calendar > lays a month on six weeks from Monday | missing | unit |
| the calendar > puts each occurrence on its day, soonest first | missing | unit |
| the calendar > starts a new event on a day at 18:00, never sooner than the next hour allows | missing | unit |
| all-day events > runs from the first midnight to the one after the last day | missing | unit |
| all-day events > shows dates, not times | missing | unit |
| all-day events > lies on each of its days, before timed events | missing | unit |
| all-day events > repeats on whole days across a clock change | missing | unit |
| the week view > is Monday to Sunday around any of its days | missing | unit |
| the week view > draws timed events on their hours, an hour long without an end | missing | unit |
| the week view > splits an event across midnight, including one begun the week before | missing | unit |
| the week view > puts overlapping events side by side | missing | unit |
| the week view > shows every occurrence of a repeating event in the week | missing | unit |
| the week view > starts a new event on an hour still to come | missing | unit |
| Longest all-day event drawn across days, and how far back to look for one still going. | missing | line 43 |
| The events still to come, then what took place (history: the server's records), without an occurrence twice. | missing | line 58 |
| Opens a calendar item's occurrence with 'onOpenEvent(id, original, past)': its event, its original start, and the record if it took place. | missing | line 103 |
| Where an event made on a day of the calendar starts: 18:00 that day, or defaultStart if that's sooner than it allows. | missing | line 115 |
| An all-day event from date input values (start, last day; 'YYYY-MM-DD'): { startTime, endTime }, unix s of this device's midnights, the end the one after the last day (null if… | missing | line 128 |
| How long an event without an end is drawn on the week (it has no length of its own), and the shortest block drawn, so a short event can still be read and clicked (minutes). | missing | line 157 |
| Minutes since this device's midnight (a clock change's day still runs 0 to 1440). | missing | line 162 |
| From earlier too, for one that began before the week and is still going. | missing | line 178 |
| The all-day events of a week, by day (eventsByDay's, without the timed ones). | missing | line 221 |
| Where an event made on an hour of the week starts: that hour, or defaultStart if that's sooner than it allows. | missing | line 226 |

### `utils/eventDisplay.js`

**missing** · 155 lines · Scheduled events in the app (server/guildEvents.js has the rules): who may do what, where an event is and when, in words.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/permissions.js`, `utils/eventCalendar.js`

Verify: no test of its own; through `src/components/events/EventEditor.test.jsx`, `src/components/events/EventsDialog.test.jsx`; on screen through `node e2e/timestamps.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The permissions that apply to 'event': its voice channel's (0 if you can't see it), else the guild's. | missing | line 9 |
| Where it is: { voice: true, label: channel name } or { voice: false, label: the location, or null when its maker didn't say }. | missing | line 34 |
| A word on when, next to its date: happening now, starting soon, waiting to be started (a voice event past its time), or null when it's more than a week away. | missing | line 44 |
| The inputs back as unix seconds (null if either is empty or invalid). | missing | line 66 |
| When an occurrence ('start', 'end': unix s, the event's own by default) is, in words: "Tuesday 6 October 2026, 20:00" (with 'withEnd', "– 22:00" too), or for an all-day event its… | missing | line 73 |
| RSVPs (server/guildEvents.js setRsvp): 'going', 'maybe', 'declined' (Can't go), or null for no answer. | missing | line 89 |
| Single dates' answers of 'from' still to come in 'event' (from its current occurrence on). | missing | line 114 |
| Your answers (rsvpAfter's shape) to 'event' when it's sent again changed, from what you had ('before', null for a new one: its creator, 'userId', is going to all of it). | missing | line 123 |
| Your answers to an event "this and following" just made from 'old' (the series it continues): the series' carries over, and single dates' from its first occurrence on when its… | missing | line 133 |
| How many answered the occurrence shown, in words ("3 of 10 going · 1 maybe · 2 on the waitlist"); "N interested" where only that is known (what took place, the editor's preview). | missing | line 141 |

### `utils/inviteLinks.js`

**missing** · 47 lines · Voicaw invite and event links in message text (for invite and event embeds).

Needs: `utils/server.js`, `utils/guildDisplay.js`

Verify: `npx vitest run src/utils/inviteLinks.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| inviteCodeFromUrl > reads codes from voicaw links | missing | unit |
| inviteCodeFromUrl > ignores other links | missing | unit |
| Where invite links come from: the address this app shares links from (guildDisplay shareOrigin), and voicaw.com's (voicaw.com and app.voicaw.com share one API, so their invites… | missing | line 6 |

### `services/attachmentCache.js`

**partial** · 173 lines · Decrypted attachments, keyed by their full attachment URL, as Promise&lt;objectURL>.

Native: `native/client/src/attachment/store.rs`, `app/src/pictures/files.rs`

Needs: `services/chunkedAttachment.js`, `services/attachmentCrypto.js`

Verify: `npx vitest run src/services/attachmentCache.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| loadDecryptedAttachment: sizes it trusts > refuses a file whose sender claims it's bigger than any file can be, without downloading | done | unit |
| loadDecryptedAttachment: sizes it trusts > refuses one the server says is bigger, before reading it | done | unit |
| loadDecryptedAttachment: sizes it trusts > stops a download without a length once it goes past the limit | done | unit |
| The same entries once decrypted, readable synchronously so a remounted attachment can render straight away instead of flashing its loading state. | missing | line 8 |
| The size of each entry's file (decrypted files are held by the browser, in memory or on disk), so a few big ones don't stay for the whole session. | partial | line 11 |
| Decrypted files in use (a video in a player, or playing on in the corner), counted by holder: dropped from the cache, they're let go of only once all have, a second after the last. | missing | unit |
| A decrypted copy that can't be read any more (`discardObjectUrl`): the next load downloads the file again. | missing | unit |
| Lets the sender reuse the local copy of a file they just uploaded instead of downloading and decrypting it again. | missing | line 65 |
| No stored file is bigger than the largest File size limit (Settings → Admin): a download claiming more (the server's Content-Length, or the sender's 's=') is refused before… | done | line 72 |
| Resolves to an object URL of the decrypted file. | partial | line 130 |
| Don't cache failures, so a later render can retry. | partial | line 141 |
| A v2 video's poster or a v1 image's thumbnail (a small still, 'p='), as an object URL. | partial | line 159 |

### `services/mediaStreamWorker.js`

**partial** · 231 lines · The service worker's half of streaming encrypted videos (the page's half is videoStream.js).

Native: `native/client/src/attachment/reader.rs`; what downloads the parts comes with requests.

Needs: `services/chunkedAttachment.js`

Verify: `npx vitest run src/services/mediaStreamWorker.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| parseRange > reads the browser's Range headers | n/a | unit |
| parseRange > refuses what it can't serve | n/a | unit |
| To the page: streaming this id failed (a download or a chunk that didn't decrypt), so it can fall back to downloading the whole file, rather than blaming the video's format. | done (`InvalidData`, or the download's own error) | line 22 |
| Chunks fetched per request: few at first (a quick start, also after a seek), then more. | done | line 28 |
| Recently decrypted chunks, per video: players re-read (the start again after reading the index at the end, a little before a seek point), and those needn't be downloaded twice. | done | line 101 |
| The plaintext bytes [start, end] of a video, fetched and decrypted only as the player reads them (no read-ahead of our own: the player's buffering decides. Tried 2026-10-08: 4 MB… | done | line 109 |
| Up to 'batch' chunks, stopping short of one already here. | done | line 150 |
| A store that ignores Range would send the whole file for every piece: give up, and the page falls back to downloading it once. | missing | line 164 |

### `services/videoStream.js`

**missing** · 100 lines · The page's half of streaming encrypted videos (see mediaStreamWorker.js): hands out /\_\_voicaw-media/&lt;id> URLs for a &lt;video>, and tells the service worker an id's file, key and size when it asks.

Needs: `services/mediaStreamWorker.js`

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/services/attachmentSave.test.js`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `message` on navigator.serviceWor |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| What the worker can do: { stream, download }, all false without an answer. | missing | line 28 |
| After a &lt;video> playing 'url' failed: whether streaming was the problem (the worker failed, or never served it), rather than a video the browser can't play. | missing | line 83 |

### `services/attachmentSave.js`

**partial** · 99 lines · Saving an encrypted attachment. A small one (or an old v1 one, which can only be decrypted whole) is downloaded, decrypted and kept as a blob: URL (attachmentCache.js), then saved.

Native: `native/client/src/attachment/store.rs`, `app/src/downloads.rs`; always to the disk as it comes, a small one too (`compare/attachments.mjs`)

Needs: `i18n/index.js`, `utils/android.js`, `utils/desktop.js`, `utils/saveFile.js`, `services/chunkedAttachment.js`, `services/attachmentCache.js`, `services/videoStream.js`

Verify: `npx vitest run src/services/attachmentSave.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| saveAttachment > decrypts a download as it arrives | partial | unit |
| saveAttachment > saves what is already decrypted straight away | missing | unit |
| saveAttachment > downloads small files and old v1 ones whole | partial | unit |
| saveAttachment > saves a big one into Downloads on Android, as it decrypts | n/a (phone) | unit |
| saveAttachment > writes a big one piece by piece in the desktop app, deleting it if the download fails | done | unit |
| saveAttachment > does nothing when the Save dialog is cancelled | done | unit |
| saveAttachment > falls back to the whole file in a browser without a worker that can save | n/a (browser) | unit |
| From this size, a v2 file is saved as it downloads; smaller ones are kept decrypted (opened again at once) and show their progress in the app. | missing | line 18 |
| The browser keeps downloading once it has the response; the frame only has to last till then. | n/a (browser) | line 82 |
| Saves the attachment 'url' ('meta', parsed by parseAttachmentUrl) as 'name'. | partial | line 87 |

### `utils/gifMarkup.js`

**partial** · 24 lines · A GIF from the picker is sent as a markdown image of Klipy's file, with its size in the URL fragment (never sent to the server), so the message reserves its box before it loads: '![GIF](https://static.klipy.com/…webp#gif&w=498&h=374)'.

Native: `native/client/src/attachment/shown.rs`, `native/client/src/gifs.rs`

Verify: `npx vitest run src/utils/gifMarkup.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| gifMarkup > writes a markdown image carrying the size | partial | unit |
| gifMarkup > reads the size back, and only from GIF URLs | done | unit |

### `utils/preferences.js`

**missing** · 73 lines · Your settings that follow your account to every device (server/preferences.js), unlike utils/privacy's per-device ones.

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/guild/GuildView.test.jsx`, `src/components/guild/NsfwAgeGate.test.jsx`; on screen through `node e2e/search.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| History imports may not show you as an imported message's author (ImportedMessagesSettings). | missing | line 17 |
| Whether the account's own have arrived (until then they're the defaults, which would show the age gate for a moment to someone who ticked long ago). | missing | line 22 |
| Changes one at once here, then saves it; put back if saving fails. | missing | line 47 |

### `utils/linkPreviews.js`

**partial** · 96 lines · Which links in a message get previews, as server/linkPreviews.js 'linksIn' decides for guild messages: not in code, spoilers, &lt;…> (written that way to keep a link plain, as in Discord) or a markdown image (an attachment or a GIF), trailing punctuation dropped, at most MAX\_LINKS, without repeats.

Needs: `utils/inviteLinks.js`, `utils/youtube.js`

Verify: `npx vitest run src/utils/linkPreviews.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| linkPreviews > hides a message that is only a GIF site link with its GIF preview | missing | unit |
| linkPreviews > finds links as the server does (server/test/linkPreviews.test.js) | partial | unit |
| linkPreviews > tells pictures and videos by their file names | partial | unit |
| linkPreviews > knows which links the app draws itself | partial | unit |
| Whether a message is only a link to a GIF site's page with its GIF as a link preview ('gifv', server/gifLinks.js), so its text is left out and only the GIF shows, as Discord does. | done | line 40 |
| Links the app draws in its own way (UrlPreviews: YouTube players, guild invite cards and event cards), so a preview made for them isn't shown as well. | partial | line 56 |

### `utils/mentions.js`

**partial** · 125 lines · Mentions, written like Discord's in message text: '&lt;@id>' (a person), '&lt;@&id>' (a guild role), '&lt;#id>' (a guild channel: anywhere, DMs too; a link to it, notifying nobody), and '@everyone' / '@here' (in a guild, everyone who can see the channel / those of them online; only with Mention Everyone, else plain text).

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/forwardMarkup.js`, `utils/timestamps.js`

Native: `client/src/suggestions.rs` (who and what's offered); the rest is in `client/src/chat` and `client/src/formatted`.

Verify: `npx vitest run src/utils/mentions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| mentions > shows mentions as @name in plain text, unknown people too | done | unit |
| mentions > shows role mentions by name too | done | unit |
| mentions > shows channel mentions as #name, unknown ones as #unknown-channel | done | unit |
| mentions > finds channels by the start of their name first, then anywhere, in the guild's order | done | unit |
| mentions > tells whether a message is for you: by name, @everyone/@here that pinged, or your roles | done | unit |
| mentions > finds people by display name or username, showing the display name | done | unit |
| mentions > suggests people, then roles, then @everyone and @here | done | unit |
| mentions > tells whether a message mentions someone | done | unit |
| mentions > finds people by the start of their name first, then anywhere in it | done | unit |
| rehypeMentions > marks mentions in message text, keeping the text around them | done | unit |
| rehypeMentions > marks role mentions and @everyone/@here (not in words or addresses) | done | unit |
| rehypeMentions > marks channel mentions | done | unit |
| rehypeMentions > leaves code and look-alikes alone | done | unit |
| Someone who isn't in the chat (any more), a role that's gone, a channel you can't see (or that's gone). | done | line 23 |
| A forward's mentions were the original's: they never ping (utils/forwardMarkup.js). | missing | line 63 |
| People ([{ id, username }]) matching what's been typed after "@" in their display name or username, best first: starting with it, then containing it; alphabetical (by the name… | done | line 77 |
| Keep room for the roles and @everyone/@here when there are many people. | done | line 108 |
| Channels ([{ id, name, type }], in the guild's order) matching what's been typed after "#", best first: names starting with it, then containing it; the guild's order within each. | done | line 113 |

### `utils/remarkDiscord.js`

**missing** · 205 lines · Makes messages' markdown Discord's (a remark plugin, after remark-gfm): - Only Discord's syntax: tables, '---' rules, headings made by underlining ('==='), headings past '###', code made by indenting, task lists, footnotes and '[x]: url' definitions stay as typed. - '\_\_text\_\_' is underline (CommonMark makes it bold); '\*\*text\*\*' stays bold. - '\|\|text\|\|' is a spoiler (hidden until clicked; MessageList's span component…

Needs: `i18n/index.js`

Verify: `npx vitest run src/utils/remarkDiscord.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| remarkDiscord > makes \_\_text\_\_ underline, keeping \*\*text\*\* bold | missing | unit |
| remarkDiscord > keeps Discord's syntax | missing | unit |
| remarkDiscord > makes a code block of ''' however it is typed | missing | unit |
| remarkDiscord > ends a code block at ''' closing its last line | missing | unit |
| remarkDiscord > leaves the rest of the code alone | missing | unit |
| remarkDiscord > leaves what Discord doesn't have as typed | missing | unit |
| remarkDiscord > makes \|\|text\|\| a spoiler, with formatting inside, but not in code | missing | unit |
| remarkDiscord > shows every blank line between blocks | missing | unit |
| remarkDiscord > hides spoilers in plain text | missing | unit |
| micromark constructs (by name) that Discord doesn't have. | missing | line 15 |
| Documents (document channels) are full markdown: all of GFM (tables, task lists, rules, every heading level), with blank lines folded as usual. | missing | line 30 |
| A code block never closed on a line of its own, because its last line ends with ''': that's its end, not code. | missing | line 68 |
| Between two blocks, every newline after the first is a blank line the sender typed. | missing | line 127 |
| The first '\|\|' in a text child at or after (index, offset). | missing | line 189 |

### `services/groupSend.js`

**missing** · 30 lines · Sends 'text' to a group DM: encrypted (and signed) with the current epoch, made first if the members changed.

Needs: `services/keyStore.js`, `services/groupService.js`, `services/groupCrypto.js`, `services/groupKeys.js`, `utils/attachmentMarkup.js`

Verify: no test of its own; through `src/services/chatSend.test.js`; on screen through `node e2e/grouppictures.mjs`, `node e2e/groupcard.mjs`

### `services/linkPreviewCrypto.js`

**missing** · 149 lines · Link previews in end-to-end encrypted chats (see Link previews in docs/messages.md): the sender's app makes them (services/linkPreviewService.js) and stores them beside the message ('link\_previews'), encrypted with the same key.

Needs: `services/encryptionService.js`, `services/groupCrypto.js`, `utils/linkPreviews.js`

Verify: `npx vitest run src/services/linkPreviewCrypto.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| DM link previews > open for the message they were made for | missing | unit |
| DM link previews > don't open on another message, after an edit or with another key | missing | unit |
| DM link previews > only show previews for links in the text | missing | unit |
| DM link previews > keep as many as fit | missing | unit |
| checkedEmbed > keeps only what an embed may have | missing | unit |
| group link previews > open only when signed by the message's sender | missing | unit |
| Only the defined fields, so a checked embed has no 'undefined' in it. | missing | line 66 |
| The embeds in an opened payload, if it's for this message ('content', 'messageText'). | missing | line 96 |

### `services/linkPreviewService.js`

**partial** · 48 lines · Link previews for a message this device sends in an end-to-end encrypted chat (see Link previews in docs/messages.md).

Native: `native/client/src/page/mod.rs`, `Chat::preview`. `node native/compare/previews.mjs`.

Needs: `utils/android.js`, `utils/privacy.js`, `utils/desktop.js`, `utils/linkPreviews.js`, `utils/pageEmbed.js`

Verify: `npx vitest run src/services/linkPreviewService.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| previewsFor > fetches the message's links, not those the app draws itself | partial | unit |
| previewsFor > remembers a link, and leaves out ones that fail | partial | unit |
| previewsFor > fetches nothing with "Show link previews" off | partial | unit |

### `utils/latestUnread.js`

**partial** · 27 lines · Every chat with unread messages, newest first: { key, userId, path, count, group }, who sent its newest unread message (the rail shows their picture under the bird), the chat it's in (clicking the picture opens it), how many are unread (its badge) and, for a group DM, the group (the rail shows its picture instead).

Native: `Directory::unread_chats`, `app/src/rail.rs`. `node native/compare/menu.mjs`. The window's own sign of what's unread comes with E6.

Verify: `npx vitest run src/utils/latestUnread.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| unreadChats > lists every chat with unread messages, newest first, with its count | done | unit |
| latestUnread > is null when nothing is unread | partial | unit |
| latestUnread > picks whoever sent the newest unread message, and the chat it is in | partial | unit |
| latestUnread > skips a group without a known sender | done | unit |
| The newest of those: { userId, path }, or null if nothing's unread. | partial | line 22 |

### `services/safetyNumber.js`

**done** · 47 lines · Safety numbers, in the style of Signal's: two people compare them (in person or on a call) to confirm neither of them is talking to a key the server swapped in.

Needs: `services/encryptionService.js`

Native: `client/src/encryption/account.rs`. `node native/compare/safety.mjs` compares it with what the other one sees in today's app.

Verify: `npx vitest run src/services/safetyNumber.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| safety numbers > are 60 digits in 12 groups, identical for both people | done | unit |
| safety numbers > change if either key is swapped | done | unit |

### `services/typingService.js`

**partial** · 48 lines · Telling the others in a chat that you're typing (server routes/typing.js): at most every RESEND\_MS while the message box has text, since they forget it after TYPING\_MS (utils/typing.js).

Needs: `utils/privacy.js`, `utils/api.js`

Verify: `npx vitest run src/services/typingService.test.js`

Native: `app/src/composer.rs`, `client/src/chat/conversation.rs`. Its test `direct_messages_and_notes`.

| Behaviour or edge case | Status | From |
|---|---|---|
| noteTyping > tells the server at most every few seconds per chat, and again after sending | partial | unit |
| noteTyping > tries again a second later when the server says it was too soon | partial | unit |
| noteTyping > never for notes, nor when turned off in Privacy | partial | unit |
| The server takes one a second per chat; told it was too soon (typing again straight after sending), it's tried again after this, unless the message was sent or the box emptied… | partial | line 10 |
| Only a hint; nothing to tell anyone, apart from trying again when it was too soon. | partial | line 30 |
| Sent the message, or emptied the box: the others stop showing you as typing when the message arrives (or after a while), so typing again should tell them again straight away. | partial | line 40 |

### `utils/searchQuery.js`

**done** · 126 lines · The search box's language, Discord's: words, '"exact phrases"', and filters 'from:user', 'mentions:user', 'in:channel', 'has:thing' (a value with spaces in quotes), 'before:date' and 'after:date' (that day not included, as Discord's; dates as shown, utils/dateFormat.js parseDate, on this device's clock). parseSearch turns it into the server's parameters (routes/guildSearch.js; the device's own search of encrypted…

In Rust: splitting what's typed, quoting a value, what's being typed at the caret. Still JS: finding people, dates, putting the parsed search together, the suggestions.

Needs: `i18n/index.js`, `utils/dateFormat.js`

Native: `client/src/search_box.rs`.

Verify: `cargo test -p voicaw-core search`; `npx vitest run src/utils/searchQuery.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| parseSearch > turns filters into ids and leaves the words | done | unit |
| parseSearch > finds people by display name when only one has it, quoted with spaces | done | unit |
| parseSearch > reports what it doesn't know | done | unit |
| parseSearch > keeps quoted phrases and ignores empty filters | done | unit |
| parseSearch > turns before: and after: into times, that day left out | done | unit |
| parseSearch > doesn't take a word that only contains a filter | done | unit |
| suggestions > offers the filters in an empty box or for a word that starts one | done | unit |
| suggestions > offers values for the filter at the caret | done | unit |
| fewer filters (DMs and groups) > leaves out in: and has:embed | done | unit |
| How a value is written in the box (quoted if it has spaces or quotes). | done | line 19 |
| The member called 'name': by username, else by display name if only one has it. | done | line 24 |
| What picking 'day' in before:'s or after:'s calendar writes: the date as dates are shown (Settings → Date & time), or 2026-10-27 if that wouldn't read back as the same day. | done | line 35 |
| What to suggest for the word the caret is at the end of: { kind: 'keys', prefix } (the filters, for an empty box or a word that starts one), { kind: 'from' \| 'mentions' \| 'in' \|… | done | line 89 |
| Dates are picked from a calendar instead (SearchDatePicker, dateInsert). | done | line 115 |

### `hooks/useOfflineChat.js`

**partial** · 63 lines · How long a chat rests before what changed is saved.

Needs: `services/offlineCopy.js`

Verify: no test of its own; through `src/hooks/useConversation.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `pagehide` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Keeps the offline copy (services/offlineCopy.js) of chat 'chat' following what its hook shows: 'messages' and 'hasMore' as the hook has them, 'live' while they came from the… | partial | line 7 |
| Saves what's waiting, after any save still running (one at a time). | partial | line 17 |
| The chat just opened is saved at once (a reload or a closed tab soon after shouldn't lose it); later changes once they rest. | partial | line 45 |
| Leaving the chat (or the page) saves what's waiting at once. | partial | line 51 |

### `utils/messageOrder.js`

**missing** · 16 lines · Where a guild message sits in its channel: by time, then id (server/routes/guildMessages.js).

Verify: no test of its own; through `src/hooks/useChannel.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/docslive.mjs`

### `services/pdf/pdfjsData.js`

**n/a** · 48 lines · PDF.js's data files (/pdfjs/&lt;folder>/&lt;file>, vite.config.js 'pdfjsAssets': character maps, standard fonts, colour profiles, image decoders) kept for offline use (PDF reader in docs/uploads.md).

Native: everything needed is in the program.

Verify: `npx vitest run src/services/pdf/pdfjsData.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| isPdfjsDataPath > knows PDF.js's data files and their list, nothing else | n/a | unit |
| keepPdfDataOffline > does nothing without a service worker (the desktop and Android apps have the files) | n/a | unit |
| keepPdfDataOffline > fetches only the files this device has not kept yet, in its version's cache | n/a | unit |
| keepPdfDataOffline > never throws when offline | n/a | unit |
| Fetches every data file this device doesn't have yet, one at a time (they're small), through the service worker, which keeps them. | n/a | line 21 |
| Offline or the like: they're kept as PDFs need them instead, and tried again next time. | n/a | line 41 |

### `services/loginCookie.js`

**missing** · 20 lines · A device logged in before logins moved into the HttpOnly cookie (2026-11-20) still has its token in localStorage: on the built-in server it's moved into the cookie (POST /session-cookie, the same session) and the token forgotten.

Needs: `utils/loginToken.js`, `utils/api.js`

Verify: no test of its own; through `src/AuthProvider.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| Not if someone logged in or out meanwhile (another tab). | missing | line 14 |

### `services/opaqueWorker.js`

**missing** · 20 lines · OPAQUE's client functions in a worker of their own (services/opaqueSession.js starts one per login, sign-up or password check and ends it after).

Verify: by hand: nothing automatic covers it

### `services/postQuantum.js`

**partial** · 233 lines · Post-quantum keys and key wrapping (docs/post-quantum.md).

In Rust: ML-KEM-768 and ML-DSA-65. Still JS: the hybrid key wrapping, account keys' signatures and storage, keys for yourself. The app doesn't use this file yet.

Needs: `services/encryptionService.js`

Verify: `cargo test -p voicaw-core post_quantum`; `npx vitest run src/services/postQuantum.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the Rust core's ML-KEM and ML-DSA > make the keys NIST has | partial | unit |
| the Rust core's ML-KEM and ML-DSA > make a new secret every time, and refuse what is malformed | partial | unit |
| account keys > are random, and give the same public keys every time | partial | unit |
| account keys > are signed by the identity key | partial | unit |
| account keys > must be well formed even when signed | partial | unit |
| account keys > have a short hash for message headers | missing | unit |
| account keys > survive today's backup code, within the server's size limit | missing | unit |
| account keys > are null in a backup without them, and refused when damaged | missing | unit |
| keys for yourself > are the same on each device, different for each purpose, and not extractable | missing | unit |
| keys for yourself > refuse an unknown purpose | missing | unit |
| hybrid key wrapping > gives the member the key, always at the same length | partial | unit |
| hybrid key wrapping > wraps for your own other devices | partial | unit |
| hybrid key wrapping > needs both halves: neither the P-256 key nor the ML-KEM seed is enough | partial | unit |
| hybrid key wrapping > doesn't open for the creator, anyone else, or as another creator's | partial | unit |
| hybrid key wrapping > is bound to its context | partial | unit |
| hybrid key wrapping > refuses an envelope changed in any part | partial | unit |
| hybrid key wrapping > refuses bad input rather than wrapping weakly | partial | unit |
| the format > is what an independent implementation reads | partial | unit |
| the format > hasn't changed (src/test/hybridWrapVector.json) | partial | unit |
| An account's post-quantum secrets, base64: 'kemSeed' (its ML-KEM-768 key pair), 'selfSecret' (what only you read: deriveSelfKey) and 'sigSeed' (an ML-DSA-65 key pair, not used… | missing | line 78 |
| The secrets in an opened key backup, or null if the account has none yet. | missing | line 92 |
| What's published for them: { kemKey, sigKeyHash } (base64). | missing | line 104 |
| True if 'kemKey' and 'sigKeyHash' are well formed and 'identityKey' signed them. | missing | line 121 |
| A short hash of an ML-KEM key (22 characters), for the encrypted header of messages: it tells a contact you have one even if the server says you don't. | missing | line 133 |
| What only you read needs no public-key encryption: its keys come from 'selfSecret', one per purpose. | missing | line 142 |
| The key that wraps: from the ML-KEM secret and the ECDH secret together, bound to the context and to everything both sides used. | missing | line 164 |
| Every part has a fixed length, so they can't run into each other. | missing | line 170 |
| Wraps 'keyBytes' (32 bytes) for one member, by whoever made it (the creator; it may be the same person, for their other devices). | missing | line 180 |
| A member opens their copy, with the creator's (checked) encryption key. -> the 32 bytes. | missing | line 205 |

## Phase 3: Websocket, push, service worker

The socket and what it feeds, notifications, and the service worker, which can't load the Rust core as it is built now. Needs phases 1, 2.

### `hooks/useAuth.js`

**missing** · 9 lines · The logged-in user ({ id, username, token } or null), provided by AuthProvider.

Verify: no test of its own; through `src/App.test.jsx`, `src/AuthProvider.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

### `utils/voiceStreams.js`

**partial** · 77 lines · Who's sharing their screen in a guild voice channel you can see ("Streaming in #lounge" on their card and in lists, as Discord's Go Live), by user id: { guildId, channelId, channelName }.

Native: `client/src/guilds` (`Guilds::stream_of`). `cargo test -p voicaw-client guilds::`; shown by `app/src/presence.rs`, `node native/compare/members.mjs`. On the card with that.

Verify: no test of its own; through `src/hooks/useGuildList.test.js`, `src/utils/ws-client.test.js`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A 'guild\_voice\_state' event: joined, changed (sharing or not) or left (state null). | done | line 40 |

### `utils/typing.js`

**partial** · 68 lines · Who is typing where, from the server's 'typing { chatId, userId }' events (see services/typingService.js for the sending side).

Verify: `npx vitest run src/utils/typing.test.js`

Native: `app/src/typing.rs`. `node native/compare/writing.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| typing store > keeps who is typing per chat, in the order they started | partial | unit |
| typing store > forgets someone after a while, unless they keep typing | partial | unit |
| typing store > forgets someone whose message arrived | partial | unit |

### `services/pushSecret.js`

**missing** · 38 lines · A random secret this device makes for its web push subscription: the server keeps its hash, and the service worker shows it to swap in a replacement subscription without a login (server routes/push.js /update-subscription; the old endpoint alone isn't proof, since the next person to log in on this browser gets the same one).

Needs: `services/settingsStore.js`

Verify: `npx vitest run src/services/pushSecret.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| push update secret > is made once, kept for the service worker, and forgotten at logout | missing | unit |
| push update secret > isn't sent when it can't be stored | missing | unit |
| The secret, made the first time it's asked for; null if it can't be stored (no IndexedDB), as the service worker couldn't show it then. | missing | line 15 |
| Only reads it (the service worker): null if this device never made one. | missing | line 29 |

### `services/cornerSlot.js`

**done** · 63 lines · The corner (Layout's .corner-players) shows one small player at a time: a watched stream or focused camera (StreamCorner), Watch Together's mini player, or a video from a message (VideoCorner).

Native: `app/src/corner_slot.rs`, its own test, `node native/compare/elsewhere.mjs` and `compare/watch-away.mjs`.

Verify: `npx vitest run src/services/cornerSlot.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the corner, one player at a time > is free until someone wants it, then theirs | done | with calls (E2) |
| the corner, one player at a time > goes to whoever wanted it first, and the next in line gets it once they let go | done | with calls (E2) |
| the corner, one player at a time > doesn't queue the same player twice, nor move it back in line | done | with calls (E2) |
| Whether 'kind' could take the corner now (it's free, or already its own). | done | with calls (E2) |
| For a player that wants the corner while 'wants': whether it has it. | done | with calls (E2) |

### `utils/videoPlayer.js`

**partial** · 101 lines · Small pieces of the video player (components/VideoPlayer.jsx).

Native: `voice::clock`, `Reader::parts` (what is loaded), `settings::Loudness`, `video::Plays` (one at a time)

Verify: `npx vitest run src/utils/videoPlayer.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| videoPlayer > formats durations like players do | done | unit |
| videoPlayer > turns a media element's buffered ranges into fractions | done | unit |
| Private mode or storage blocked: just not remembered. | done | line 43 |
| Only one video plays at a time: starting one pauses the one before (and closes one playing on in the corner or its own window, services/floatingVideo.js). | done | `compare/corner.mjs` |

### `services/floatingVideo.js`

**partial** · 218 lines · A video from a message playing on outside its message (components/VideoPlayer.jsx): small in the corner (VideoCorner) once you left its chat or page while it played (or scrolled it out of view, Settings → Appearance → Picture in picture), or in a window of its own (Pop out, VideoPopout).

Needs: `services/cornerSlot.js`, `utils/videoPlayer.js`

Native: `native/app/src/film/away.rs`

Verify: `npx vitest run src/services/floatingVideo.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `loadedmetadata` on element |  | done | `compare/corner.mjs` |
| listens | `pagehide` on window |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| a video playing on outside its message > goes to the corner (taking it) and waits in the page, playing, until the corner holds it | done | `compare/corner.mjs` |
| a video playing on outside its message > is refused the corner while a stream or Watch Together has it (first come, first served) | done | with calls (E2) |
| a video playing on outside its message > gives the corner up when it moves to a window, and back only if still free | partial (written, not tried) | with calls (E2) |
| a video playing on outside its message > is taken back by its own player only | done | `compare/corner.mjs` |
| a video playing on outside its message > closing stops it and frees what it held | done | `compare/corner.mjs` |
| a video playing on outside its message > another video starting replaces it; playing it again does not | done | `compare/corner.mjs` |
| a video playing on outside its message > a second video floating closes the first | done | `compare/corner.mjs` |
| a video playing on outside its message > Bring back hands it to its message's player if one is on the page, else the corner | done | `compare/corner.mjs` |
| a video playing on outside its message > Bring back with nowhere to go (no player, corner taken) stops it | partial (written, not tried) | with calls (E2) |
| a deleted message\'s video > stops in the corner (or its window) when its message is deleted | done | `compare/corner.mjs` |
| a deleted message\'s video > isn't handed to the corner once deleted (its player going with the message) | partial | written, not tried |
| a deleted message\'s video > stops when its whole thread or bot conversation is deleted | partial | bots' chats are written, not tried; threads come with guilds (E3) |
| Where a handed-off video waits (in the page, playing) until the corner or the window takes it: moving it there in the same task as its player going keeps it playing. | n/a (browser) | line 42 |
| Messages (and chats) deleted, by anyone on any device: a video from one stops rather than carrying on in the corner or its window. | partial | a direct message: `compare/corner.mjs`; groups, guilds and bots not tried |
| A websocket event (utils/ws-client.js, before the chats hear of it): if it deletes a message or a chat, its video stops. | partial | a direct message: `compare/corner.mjs`; groups, guilds and bots not tried |
| A player letting its playing video go on: to the corner (refused, false, while a stream or Watch Together has it, or when its message was deleted) or a window. | done | `compare/corner.mjs` |
| A player on a page for 'key': 'take(entry)' gets the video back when it's brought back. | done | `compare/corner.mjs` |
| The player for 'key' takes its video back (it's showing again): the entry, or null when it isn't this one's. | done | `compare/corner.mjs` |
| Bring back (the window's note or the window closing): to its message's player if one is on the page, else to the corner if free; else it stops. | done | `compare/corner.mjs` |

### `sounds/sounds.js`

**partial** · 381 lines · The app's sound effects (soundList.js has them all): played with one shared Web Audio context, as oscillator tones or, for a sound with a 'file', that file.

Needs: `utils/presence.js`, `utils/android.js`, `utils/desktop.js`, `sounds/soundList.js`, `voice/audioSettings.js`

Native: `app/src/sounds.rs`, `client/src/sounds.rs`; `node native/compare/calling.mjs`. The message sound comes with notifications (E6), choosing and trying them with Settings (E5), Soundboards': `app/src/soundboard.rs`.

Verify: `npx vitest run src/sounds/sounds.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `visibilitychange` on document |  | n/a (browser) | unit |
| listens | `message` on navigator.serviceWor |  | n/a (browser) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| sounds > plays a sound as its tone, at the chosen volume | done | unit |
| sounds > plays a sound's file turned down, every time | missing | unit |
| sounds > falls back to its tone without the file: detuned pairs through a closing lowpass | missing | unit |
| sounds > skips sounds turned off (and everything at volume 0), but previews them | partial (trying one comes with E5) | unit |
| sounds > remembers the choices on this device | done | unit |
| sounds > dings once for a burst of messages | missing | unit |
| sounds > loops a ring until stopped, then cuts it off | done | unit |
| sounds > plays a sound file when one is given, and falls back to the tone without it | missing | unit |
| sounds > plays the message sound in front, and behind other windows once its audio has started | missing | unit |
| sounds > leaves the sound to the notification on a phone when not in front | n/a (phone) | unit |
| on an iPhone > starts no audio for a tap, only for a sound, and lets it go afterwards | n/a (phone) | unit |
| on an iPhone > lets the audio go as soon as the app is hidden | n/a (phone) | unit |
| on an iPhone > skips sounds before a tap; a ring starts sounding once there is one | n/a (phone) | unit |
| on an iPhone > leaves the Message sound to the notification, unless it is turned off | n/a (phone) | unit |
| on an iPhone > dings once for several tabs | n/a (phone) | unit |
| on an iPhone > tells the service worker whether it plays the sound | n/a (phone) | unit |
| iPhones and iPads: a running audio context can stop other apps' music (a friend of the user's did whenever Voicaw was opened, iOS 27), and iOS starts one again by itself each time… | n/a (phone) | line 65 |
| iOS lets it run without a tap from then on | n/a (phone) | line 72 |
| Asked every time: 'state' still says 'running' just after a suspend, and Safari has an 'interrupted' of its own. | n/a (phone) | line 83 |
| The context, running (or about to), or null when it can't be. | n/a (browser) | line 106 |
| Without a tap it wouldn't start, and everything played meanwhile would sound at once later. | n/a (browser) | line 110 |
| Starts the audio context on the first click or key press (a context made before one stays suspended), so a sound that comes later (a message, a ring) can play. | n/a (browser) | line 121 |
| Called while joining voice, from the click: on iPhones it's what lets the sounds that come later without one (people joining, the soundboard) play. | n/a (phone) | line 137 |
| Plays a sound once, if it's on ('preview': anyway, for Settings). | partial (trying one comes with E5) | line 235 |
| Soundboard sounds (voice/soundboard.js): a file by its address, decoded once and kept (the last MAX\_CLIPS), played at 'volume' (not the app sounds' volume) for at most… | done | line 252 |
| One looping sound at a time (the rings), every 'every' ms until stopLoop(). | done | line 305 |
| Asks for the context each time: on iPhones it may only be able to start by a later ring. | n/a (phone) | line 314 |
| Cuts off anything still sounding. | done | line 332 |
| The server says a message arrived that you'd be notified about (server/push.js), in front of you or not. | missing | line 337 |
| Several tabs open in one browser ding once: whichever takes the lock first, held for the sound's minGap so the others find it taken. | n/a (browser) | line 354 |
| Before showing a message notification, the service worker asks the open pages whether one of them plays the sound itself (the notification then stays quiet). | n/a (browser) | line 372 |

### `utils/catchUp.js`

**partial** · 91 lines · Chats load their history once, then follow the websocket.

Needs: `utils/botComponents.js`

Verify: `npx vitest run src/utils/catchUp.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `visibilitychange` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| mergeNewestPage > adds what was missed, keeping the rows already shown as they are | partial | unit |
| mergeNewestPage > returns the same list when nothing changed | partial | unit |
| mergeNewestPage > applies missed edits and deletes within the page, keeping its own fields | partial | unit |
| mergeNewestPage > keeps messages being sent last, and one the page already has becomes the stored row | partial | unit |
| mergeNewestPage > starts again from the page when more than a page was missed | partial | unit |
| mergeNewestPage > leaves an empty page alone | partial | unit |
| mergeNewestPage > orders by position in guild channels, where imported messages have old times and new ids | missing | unit |
| message positions > sorts by time, then id, and finds the highest id to mark read | missing | unit |
| Hidden for less than this, the socket can't have been closed for being silent (the server's heartbeat is 30 s), so switching tabs doesn't fetch anything. | missing | line 10 |
| A row the server stores (not one being sent, nor a bot's ephemeral reply, kept only here). | partial | line 38 |
| The rows before the page, as they are (ephemeral ones among them too). | partial | line 57 |
| The server's fields over this device's own (clientKey...); the same object if none changed. | partial | line 82 |

### `services/pushService.js`

**missing** · 226 lines · Web push for this device: permission, the browser's push subscription, and keeping the server's copy of it current.

Imports in a circle with `utils/ws-client.js`: port together.

Needs: `i18n/index.js`, `utils/android.js`, `utils/api.js`, `utils/desktop.js`, `services/pushSecret.js`, `utils/ws-client.js`

Verify: `npx vitest run src/services/pushService.test.js src/services/pushService.android.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| getPushStatus > tells iPhone users in Safari they need the Home Screen app | missing | unit |
| getPushStatus > reports unsupported browsers | missing | unit |
| getPushStatus > works in the installed iPhone app | missing | unit |
| getPushStatus > reflects the browser permission and the in-app off switch | missing | unit |
| ensureSubscription > re-sends an existing subscription for our key without re-subscribing | missing | unit |
| ensureSubscription > replaces a subscription made for a different server key | missing | unit |
| push service failures > explains "push service error" (e.g. Brave with Google push off) instead of the raw error | missing | unit |
| push service failures > passes other subscribe errors through unchanged | missing | unit |
| enableNotifications > asks for permission before anything else, so iOS counts it as user-initiated | missing | unit |
| enableNotifications > does not subscribe when the user says no | missing | unit |
| enableNotifications > clears a previous in-app "off" | missing | unit |
| disableNotificationsOnThisDevice > tells the server to forget this device, then unsubscribes | missing | unit |
| disableNotificationsOnThisDevice > remembers the choice when the user turns notifications off | missing | unit |
| closeNotifications > closes the browser's notifications for the chat that was read | missing | unit |
| closeNotifications > does nothing without a service worker | missing | unit |
| closeReadNotifications > asks which shown chats were read elsewhere and closes those | missing | unit |
| closeReadNotifications > asks nothing when no chat notification is up, and fails quietly | missing | unit |
| notifications in the Android app > follows Android's permission, and says when the build can't push | missing | unit |
| notifications in the Android app > asks Android, then registers the phone's token and key | missing | unit |
| notifications in the Android app > registers without a VAPID key | missing | unit |
| notifications in the Android app > lets the phone show pushes again once its token is registered | missing | unit |
| notifications in the Android app > doesn't if the server didn't take the token | missing | unit |
| notifications in the Android app > tells the server to forget the phone when turned off | missing | unit |
| Set when the user turns notifications off on this device, so opening the app doesn't quietly subscribe again just because the browser permission is still granted. | missing | line 16 |
| One of: 'needs-install' - iOS/iPadOS in the browser: web push only works from the Home Screen app 'unsupported' - this browser can't do web push 'denied' - the user… | missing | line 33 |
| some browsers don't expose it; assume unchanged | missing | line 68 |
| navigator.serviceWorker.ready never settles if no service worker is registered. | missing | line 73 |
| Chrome-family browsers report their push service refusing or being unreachable as "Registration failed - push service error". | missing | line 83 |
| The token is this login's now (the server moves it from any earlier account): its pushes may show again. | missing | line 102 |
| Call directly from a click/tap handler: iOS only shows the permission prompt in response to a user gesture, and awaiting anything before requestPermission() loses the gesture. | missing | line 131 |
| Stops notifications to this device: tells the server, then drops the subscription. | missing | line 153 |
| The notification tagged 'tag' is done with ('notification\_clear' from server/push.js: its chat was read, or a reaction's chat shown): it goes from this device, the browser's… | missing | line 186 |
| (older copies of the app can't) | missing | line 190 |
| Closes this browser's notifications for chats read since, on another device: a clear only reaches a browser with a page open (web push must show something), so one that was closed… | missing | line 203 |
| Offline, or no service worker: they stay until next time. | missing | line 217 |

### `utils/ws-client.js`

**missing** · 659 lines · This client's own connection: 'connecting' \| 'online' \| 'offline' (logged out, or the device has no network).

Imports in a circle with `services/pushService.js`: port together.

Needs: `utils/presence.js`, `utils/server.js`, `utils/activities.js`, `utils/voiceStreams.js`, `utils/profiles.js`, `utils/typing.js`, `utils/loginToken.js`, `utils/connection.js`, `utils/api.js`, `services/floatingVideo.js`, `sounds/sounds.js`, `utils/catchUp.js` and 1 more

Verify: `npx vitest run src/utils/ws-client.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `offline` on window |  | missing | unit |
| listens | `online` on window |  | missing | unit |
| listens | `visibilitychange` on document |  | missing | by hand |
| listens | `focus` on window |  | missing | by hand |
| listens | `blur` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| connectWebSocket > does nothing when no token is stored | missing | unit |
| connectWebSocket > opens a socket and sends an identify message once connected | missing | unit |
| logged in by cookie > identifies with a one-time ticket from the API, never a token | missing | unit |
| logged in by cookie > takes the ticket being refused for the login as logged out, anything else as a retry | missing | unit |
| logged in by cookie > asks again when the server did not know the ticket (4001), without logging out | missing | unit |
| logged in by cookie > does not open a second socket if already connected | missing | unit |
| message routing > routes new\_dm events only to new-dm listeners | missing | unit |
| message routing > routes delete\_dm events to delete listeners | missing | unit |
| message routing > routes edit\_dm events to edit listeners | missing | unit |
| message routing > keeps online status from the snapshot and user\_status events | missing | unit |
| message routing > ignores malformed messages without throwing | missing | unit |
| message routing > lets a listener unsubscribe itself | missing | unit |
| closeWebSocket > closes the socket and clears listeners | missing | unit |
| closeWebSocket > cancels a pending reconnect attempt | missing | unit |
| reconnect behavior > attempts to reconnect 3s after an unexpected close | missing | unit |
| reconnect behavior > logs out once when logged out elsewhere, and does not reconnect | missing | unit |
| reconnect behavior > logs out when the server refuses the token | missing | unit |
| reconnect behavior > reloads onto a new login saved meanwhile instead of logging out | missing | unit |
| reconnect behavior > still logs out when the saved token is the same login renewed | missing | unit |
| checkConnection > does nothing until the server has answered a ping (an older server does not) | missing | unit |
| checkConnection > keeps a socket that answers | missing | unit |
| checkConnection > gives up a socket that doesn't answer and connects again, coming back online | missing | unit |
| presence > reports the open chat whenever it changes | missing | unit |
| presence > closes the open chat's notifications, here and when it was read elsewhere | missing | unit |
| presence > re-sends presence periodically so the server knows it is still current | missing | unit |
| presence > reports going idle after ten minutes without input | missing | unit |
| presence > stops sending presence once closed | missing | unit |
| When the socket next tries to reconnect (ms), while one is waiting (the connection strip). | missing | line 48 |
| Presence: tells the server whether this client is on screen and which conversation it shows, so it can skip push notifications for a chat the user is already reading. | missing | line 67 |
| The desktop app gets its notifications here instead of by web push (see onNotification). | missing | line 92 |
| It drops reactions it shouldn't show (services/pushNotifications.js), so the server sends it those in encrypted chats too, which browsers never get (server/push.js). | missing | line 94 |
| Input (or coming back to the app): active again, which the server hears at once if this device had gone idle. | missing | line 100 |
| A chat on screen also takes its notifications on this device down (what the server's 'notification\_clear' can't reach: a browser that wasn't open when the chat was read elsewhere). | missing | line 108 |
| This device's activities (the desktop app's Rich Presence, hooks/useDesktopApp.js), shared on this socket ([]: none). | missing | line 129 |
| A phone that slept or changed network can keep a socket that looks open but is dead (the server dropped it long ago), and the browser may not notice for minutes, meanwhile getting… | missing | line 161 |
| A login kept in the cookie can't reach the socket's host (server/auth.js): the page asks the API for a one-time ticket and identifies with that. | missing | line 209 |
| Still connecting for this login (Login connects, then Layout mounts at once when the login was on a page of the app, such as a link to a chat): a second socket would take 'ws'… | missing | line 234 |
| Presence first, so the server already knows this device's status when it identifies. | missing | line 252 |
| A deleted message's video stops, before its chat takes the message off the page (which would otherwise hand a playing video to the corner). | missing | line 270 |
| The login page says why (Login.jsx), once. | missing | line 348 |
| Identified: from now on chats' events come this way. | missing | line 376 |
| A socket closed on purpose (logout) or already replaced: nothing to do. | missing | line 392 |
| The server refused this login (logged out from another device, the account deleted, or the token no longer valid): no point reconnecting with it. | missing | line 397 |
| Try to reconnect after short delay | missing | line 407 |
| The connection strip's Try now: reconnect at once instead of waiting. | missing | line 425 |
| Tells the server again whether to send this device notifications (after turning them on or off). | missing | line 477 |
| Set (sessionStorage) when this account was just suspended: { reason }, for the login page. | missing | line 583 |
| Admins: someone asked to join the Android app's test, or another admin dealt with a request. | missing | line 624 |
| Once per socket: the server says so, then closes it. | missing | line 630 |
| The socket's login ended, but another one is saved now: this page slept (a background tab, a laptop's lid) while another tab logged out and in again. | missing | line 634 |

### `utils/inFront.js`

**partial** · 30 lines · Whether the app is in front: its page visible and its window focused. In master since 2026-12-31.

Native: `app/src/connection.rs` (`is_in_front`, `InFront`). Notifications come with E6.

Verify: through `useInFront.test.jsx`; `node e2e/awayread.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A chat's notifications go once the app is in front with it open, not before | missing | `utils/ws-client.js` |

### `hooks/useInFront.js`

**done** · 54 lines · A chat is read only while the app is in front (`docs/realtime.md`).

Native: `app/src/messages/reading.rs`, `app/src/messages/open.rs` (`send_read`), `client/src/directory/mod.rs` and `client/src/guilds/mod.rs` (`set_in_front`); `node native/compare/away-read.mjs`

Verify: `npx vitest run src/hooks/useInFront.test.jsx`; `node e2e/awayread.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Reads at once in front; otherwise only the latest, once back | done | unit |
| Reads on a focus even when no blur was reported | done | unit |
| Doesn't read a chat that was left meanwhile | done | unit |
| Tries a failed read again, every 5 s, six tries in all | done | unit |
| The open chat counts as unread like any other while the app isn't in front (its dot and badge) | done | `components/Layout.jsx` |

### `electron/idle.js`

**done** · 16 lines · How long the computer has had no input, or that it's locked: a presence says it (`awayMs`), and phones stay quiet meanwhile (`server/phonePushes.js`).

Native: `desktop/src/idle.rs`, `client/src/server/live.rs` (`Used`), `app/src/session.rs`; `cargo test -p voicaw-desktop --test idle`

Verify: `npx vitest run test/idle.test.js` in `electron/`

| Behaviour or edge case | Status | From |
|---|---|---|
| Says how long, and whether the computer is locked (a day then) | done | unit |
| Nothing where it cannot tell (Wayland): input in Voicaw counts | done | unit |
| `awayMs` in each presence, asked for every 15 s; the online status keeps to input here (`idleIn`) | done | `utils/ws-client.test.js` |

### `utils/blocks.js`

**partial** · 67 lines · Who you've blocked (server/blocks.js): their messages are collapsed in guilds and groups ("Blocked message · Show"), your DM with them is closed (no messages or calls either way), and you aren't notified about them.

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/blockmenu.mjs`, `node e2e/login.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The blocked ids (a Set), redrawing when it changes. | partial | line 53 |
| The blocked webhooks ([{ id, name, guild\_id, guild\_name }]), redrawing when they change. | partial | line 58 |

### `utils/friends.js`

**partial** · 87 lines · Your friends and friend requests (server/friends.js): the DM list shows friends and whoever you have a conversation with (visibleInDmList), and the Friends page lists them.

Needs: `utils/api.js`

Verify: `npx vitest run src/utils/friends.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| bumpConversation > moves the conversation to the top with its new time | partial | unit |
| bumpConversation > starts a conversation with someone who had none | partial | unit |
| bumpConversation > keeps the order for an older message | partial | unit |
| bumpConversation > leaves the list alone for someone not in it | partial | unit |
| /dms-list's rows after a DM with 'otherId' at 'timestamp' (sent or received): that person's latest time moves on, and they move to the top, keeping the server's order (most recent… | partial | line 61 |
| The same, read once (a menu being built). | partial | line 80 |

### `utils/adminUsers.js`

**missing** · 31 lines · For global admins: who's an admin and who's suspended (GET /admin/users), so a person's right-click menu (utils/personMenu.js) can offer Suspend or Lift Suspension, Make or Remove Admin.

Needs: `utils/api.js`, `services/reportService.js`

Verify: no test of its own; through `src/utils/personMenu.test.js`; on screen through `node e2e/moderation.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Read once, while a menu is being built. | missing | line 22 |

### `hooks/usePresence.js`

**missing** · 9 lines · Re-renders when anyone's online status changes; returns 'presenceOf' (utils/presence.js).

Needs: `utils/presence.js`

Verify: no test of its own; through `src/components/Dm.test.jsx`, `src/components/DmSidebar.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

### `hooks/useActivities.js`

**missing** · 9 lines · Re-renders when anyone's activities change; returns 'activitiesOf(userId)' (utils/activities.js).

Needs: `utils/activities.js`

Verify: no test of its own; through `src/components/Activities.test.jsx`, `src/components/Friends.test.jsx`; on screen through `node e2e/richpresence.mjs`, `node e2e/voicestream.mjs`

### `utils/adminAlerts.js`

**missing** · 23 lines · What's waiting for a global admin (server/adminAlerts.js): open reports, accounts waiting for approval and Android tester requests not yet added.

Verify: no test of its own; through `src/components/UserPanel.test.jsx`; on screen through `node e2e/copyids.mjs`, `node e2e/safearea.mjs`

### `services/pushNotifications.js`

**missing** · 351 lines · Turns a web push payload (see server/push.js) into the notification the service worker shows.

Needs: `i18n/index.js`, `services/settingsStore.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/contactKeys.js`, `services/groupCrypto.js`, `services/groupCache.js`, `utils/pollMarkup.js`, `utils/attachmentMarkup.js`, `emoji/customEmoji.js`, `utils/mentions.js`, `utils/remarkDiscord.js`

Verify: `npx vitest run src/services/pushNotifications.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| notificationFromPush > gives a ringing call Answer and Decline and a ring-like buzz, and a missed one neither | missing | unit |
| notificationFromPush > decrypts the preview with the sender key this device remembered, one notification per chat | missing | unit |
| notificationFromPush > summarises attachments instead of showing their URLs and keys | missing | unit |
| notificationFromPush > shows mentions of the two people by name | missing | unit |
| notificationFromPush > truncates long previews | missing | unit |
| notificationFromPush > shows no preview for a sender whose key this device has not checked yet | missing | unit |
| with the sender's keys in the push > checks them as opening the chat would, then shows the text | missing | unit |
| with the sender's keys in the push > falls back to the remembered key when they do not check out (changed identity, bad signature) | missing | unit |
| with the sender's keys in the push > a key that is not the real sender's gets nothing | missing | unit |
| with the sender's keys in the push > never remembers keys for an account other than the one logged in here | missing | unit |
| with the sender's keys in the push > fails closed if the server swapped sender and recipient | missing | unit |
| with the sender's keys in the push > falls back when previews are off, the device is logged out, or there is no ciphertext | missing | unit |
| with the sender's keys in the push > leaves guild messages' and bot DMs' text out when previews are off | missing | unit |
| with the sender's keys in the push > shows non-DM pushes (e.g. the test notification) as sent | missing | unit |
| group notifications > decrypts the group's name and the message with the keys saved on the device | missing | unit |
| group notifications > titles a group without a name with the others' names | missing | unit |
| group notifications > doesn't show a message whose signature isn't its sender's, nor one when previews are off | missing | unit |
| group notifications > keeps a newer name the device has seen over an older one in the push | missing | unit |
| group notifications > falls back to the push as sent for a group never opened on this device, or a call | missing | unit |
| reaction notifications > words a guild reaction from its emoji and the message, without the text when previews are off | missing | unit |
| reaction notifications > opens a DM reaction with the key this device checked, and the message for a preview | missing | unit |
| reaction notifications > shows nothing for a poll vote or an added answer | missing | unit |
| reaction notifications > shows nothing for a reaction it can't open: unchecked key, swapped people, another message | missing | unit |
| in groups > opens a signed reaction with the group's saved keys | missing | unit |
| in groups > shows nothing for a vote, a reaction not signed by its reactor, someone else's message or an unknown group | missing | unit |
| in groups > words admins' notifications on the device, with how many are waiting | missing | unit |
| in groups > words friend requests on the device, titled with the person | missing | unit |
| "pinned a message" and "poll ended" notifications > words a DM pin with the pinned message's text, opened with the checked key | missing | unit |
| "pinned a message" and "poll ended" notifications > words a closed poll with its question, the author's own as theirs | missing | unit |
| "pinned a message" and "poll ended" notifications > words a guild's from its preview, leaving it out when previews are off | missing | unit |
| "pinned a message" and "poll ended" notifications > opens a group one with the saved keys, only if signed by its sender | missing | unit |
| a notification's click > opens only the app's own pages | missing | unit |
| The sender's encryption key for a DM push to decrypt with, or null. | missing | line 29 |
| A remembered key that isn't the sender's current one just fails to decrypt (fails closed). | missing | line 50 |
| DM pushes carry the end-to-end encrypted message when it fits in a push. | missing | line 54 |
| A DM can only name its two people: the sender (the title) and the recipient. | missing | line 67 |
| Group pushes (messages and calls) carry the group's encrypted name, and messages the signed, encrypted message when it fits. | missing | line 83 |
| logged out, or the group was never opened here | missing | line 91 |
| Only from someone in the group as this device last saw it (see renamerIsMember). | missing | line 99 |
| "Reacted 👍 to your message: &lt;its text>" ('text' null: without it). | missing | line 129 |
| A reaction to your message in a DM: opened with the reactor's key this device has already checked and remembered (never a key from the push), bound to the message, its two people… | missing | line 136 |
| The same in a group: the group keys saved on this device (groupCache.js), and the reaction only if its signature is the reactor's. -> { title, body } or null. | missing | line 159 |
| Someone reacted to your message (server/reactionPushes.js). | missing | line 189 |
| The plaintext of the message a "pinned" or "poll ended" push is about ('messageCiphertext'), opened like a preview: in a DM with the other person's key this device checked (never… | missing | line 207 |
| A "pinned a message" or "poll ended" row (server/systemPushes.js, 'system' 'pin' / 'poll\_end'), worded here: "Pinned a message: &lt;its text>", "Ann's poll “&lt;question>” has closed". | missing | line 234 |
| A group's title is the group, so it says who pinned; a DM's and a guild's title already do. | missing | line 257 |
| Pushes whose body is a message's text, which Settings → Privacy's "Show message text in notifications" (settingsStore 'notificationPreviews') leaves out. | missing | line 262 |
| A call ringing (server/calls.js 'push'): Answer and Decline buttons where the browser has them (Chrome and Edge; Safari and Firefox show none), and a ring-like buzz on phones that… | missing | line 300 |
| One notification per conversation: a newer message replaces the older one... | missing | line 335 |

### `services/callNotificationActions.js`

**missing** · 23 lines · A ringing call's Answer or Decline on a browser's notification (pushNotifications.js shows the buttons) with no page open: the service worker keeps it here and opens the app, which does it once logged in (hooks/useNotificationCallActions.js).

Needs: `services/settingsStore.js`

Verify: `npx vitest run src/services/callNotificationActions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| a call notification button saved for the app to do > is done once | missing | unit |
| a call notification button saved for the app to do > is dropped once too old (the app started long after, or Android handed an old start over) | missing | unit |
| a call notification button saved for the app to do > ignores anything that is not answer or decline | missing | unit |
| The action saved for the app to do, once (it's forgotten as it's read), or null. | missing | line 15 |

### `hooks/useCatchUp.js`

**partial** · 60 lines · Runs 'fetchNewest' (async) whenever the open chat may have missed messages (utils/catchUp.js), while 'enabled' (its history is loaded from the server).

Needs: `utils/catchUp.js`

Verify: no test of its own; through `src/hooks/useChannel.test.jsx`, `src/hooks/useConversation.test.jsx`; on screen through `node e2e/botdms.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The next signal (the socket reopening) tries again. | partial | line 35 |

### `android/notifyPage.js`

**missing** · 56 lines · The Android app's hidden page (notify.html).

Needs: `i18n/index.js`, `utils/androidApi.js`, `services/callService.js`, `services/pushNotifications.js`

Verify: `npx vitest run src/android/notifyPage.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the Android app's notification page > says it is ready | missing | unit |
| the Android app's notification page > words a notification as the service worker would | missing | unit |
| the Android app's notification page > declines a call, and reports failures | missing | unit |
| A reaction not to show (a poll vote, or one that won't open): Notifications.java drops it. | missing | line 19 |

### `service-worker.js`

**missing** · 217 lines · Inject manifest generated by VitePWA

Needs: `utils/server.js`, `services/pushSecret.js`, `emoji/emojiSheets.js`, `services/mediaStreamWorker.js`, `services/pushNotifications.js`, `services/callNotificationActions.js`, `services/pdf/pdfjsData.js`

Verify: by hand: nothing automatic covers it

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `message` on self |  | missing | by hand |
| listens | `fetch` on self |  | missing | by hand |
| listens | `install` on self |  | missing | by hand |
| listens | `activate` on self |  | missing | by hand |
| listens | `push` on self |  | missing | by hand |
| listens | `notificationclick` on self |  | missing | by hand |
| listens | `pushsubscriptionchange` on self |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A new version installs alongside the old one and waits; the app shows an Update button, which sends this (workbox-window's messageSkipWaiting) to switch over. | missing | line 16 |
| The page checks this worker can stream encrypted videos (an older one can't), and save files (since 2026-10-08; older ones answered 'true'). | missing | line 20 |
| Opening the app without a connection (the offline copy, services/offlineCopy.js): a page load still asks the network first, as without this worker, and only when that fails gets… | missing | line 25 |
| Encrypted videos, streamed and seeked a piece at a time, and files saved without the page holding them (services/mediaStreamWorker.js). | missing | line 34 |
| Emoji images (/emoji/&lt;codepoints>.svg and the picker's sprite sheets, /emoji/sheets/&lt;key>/&lt;name>.webp, see vite.config.js): cache-first, kept per Twemoji version. | missing | line 40 |
| Fetched as soon as this worker installs, so even the first picker opened shows at once: the default-tone sheets, and the message action sheet's default quick reactions… | missing | line 48 |
| Offline or the like: they're fetched when first shown instead. | missing | line 66 |
| Sprite sheets of an older layout (a new emoji data version or LAYOUT\_VERSION). | missing | line 88 |
| PDF.js's data files (/pdfjs/..., services/pdf/pdfjsData.js): cache-first, kept per PDF.js version, so a PDF that needs one (CJK text without its own fonts, a JPEG 2000 picture...)… | missing | line 99 |
| Every push must show a notification (browsers, Safari especially, revoke push for sites that don't). | missing | line 134 |
| When one of the app's pages plays its own Message sound for it (sounds/sounds.js), the notification itself stays quiet. | missing | line 139 |
| Asks each open page whether it plays the Message sound (sounds.js handlesMessageSound). | missing | line 146 |
| A ringing call's Answer or Decline (pushNotifications.js): an open page does it (it has the login; this worker doesn't); with none open, the app opens and does it as it starts… | missing | line 165 |
| The app navigates itself (SWMessageHandler in App.jsx) to keep its state; told first, so a browser refusing the focus doesn't lose it. | missing | line 182 |
| Not allowed to bring that window forward: open the chat in a new one instead. | missing | line 190 |
| The push service replaced our subscription (e.g. it expired). | missing | line 197 |

## Phase 4: Emoji and spellcheck

The emoji data and usage, and the spellchecker. Needs phases 1, 2, 3.

### `emoji/emojiContext.js`

**missing** · 9 lines · The loaded emoji index (see emojiIndex.js), or null while it's loading.

Verify: no test of its own; through `src/components/EmojiPicker.test.jsx`, `src/components/MessageActionSheet.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `emoji/emojiIndex.js`

**partial** · 159 lines · Default (Unicode) emoji, Discord-style: data from @emoji-mart/data (Unicode 15, Twitter set: only emoji Twemoji has art for) and images from @twemoji/svg, served by this app at /emoji/&lt;file>.svg (see the twemojiAssets plugin in vite.config.js), so nothing is fetched from a third party and a new install needs no setup.

Needs: `i18n/index.js`, `emoji/emojiSheets.js`, `emoji/twemojiFile.js`

Native: `client/src/emoji.rs`, `client/src/emoji/all.rs`; the pictures are a font's. `cargo test -p voicaw-client emoji`.

Verify: `npx vitest run src/emoji/emojiIndex.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| emoji index > has an image for every emoji and skin tone the picker can show | partial | unit |
| emoji index > maps code points to Twemoji file names | partial | unit |
| emoji index > groups emoji into Discord-like categories | partial | unit |
| emoji index > looks up shortcodes and aliases | partial | unit |
| emoji index > searches shortcodes first, then names and keywords | partial | unit |
| emoji index > searches several words | partial | unit |
| splitting text into emoji > finds emoji, preferring whole sequences over their parts | partial | unit |
| splitting text into emoji > recognises emoji typed without the FE0F variation selector | partial | unit |
| splitting text into emoji > leaves plain text and digits alone | partial | unit |
| splitting text into emoji > detects emoji-only messages (up to 27) | partial | unit |
| isEmojiOnly with custom emoji > counts custom emoji as emoji | done | unit |
| Discord shows messages made only of emoji (up to 27, custom ones included) larger. | partial | line 147 |

### `emoji/emojiUsage.js`

**partial** · 234 lines · Your emoji preferences (like Discord's "Frequently Used" and skin tone), following your account to every device.

Needs: `utils/api.js`, `utils/ws-client.js`, `services/encryptionService.js`, `services/keyStore.js`

Native: `client/src/emoji/used.rs`. `cargo test -p voicaw-client emoji` (with today's app).

Verify: `npx vitest run src/emoji/emojiUsage.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `visibilitychange` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| emoji usage > loads the account's, counts uses and saves them encrypted, a burst at once | partial | unit |
| emoji usage > counts reactions apart, saved encrypted and kept across another save | partial | unit |
| emoji usage > reads a copy saved before reactions were counted apart, and keeps reaction counts fitting | partial | unit |
| emoji usage > is the account's, not the device's: forgotten on logging out | partial | unit |
| emoji usage > is always the same size, and only opens with the same account | partial | unit |
| emoji usage > takes another device's newer save and adds this one's uses on top | partial | unit |
| emoji usage > doesn't count twice when its own save's event beats the reply | partial | unit |
| emoji usage > moves what this device kept before into the account, the account's tone first | missing | unit |
| emoji usage > takes this device's old tone when the account has none | missing | unit |
| Where they were kept per device before; moved into the account at its first login here. | missing | line 15 |
| the same, reactions only (the quick reactions) | partial | line 21 |
| 0-5, undefined if never chosen | partial | line 22 |
| A tone chosen before tones followed the account doesn't override the account's. | missing | line 31 |
| One reaction added with this emoji (it counts for recordEmojiUse only if that's called too). | partial | line 47 |
| The skin to use for an emoji given a tone (emoji without skin tones have one skin). | partial | line 78 |
| What this device kept before (legacy localStorage), as changes to make to the account's. | missing | line 83 |
| The server's copy from a load or another device's save. | partial | line 130 |
| saved once the account's own have arrived | partial | line 142 |
| Kept on this device until the next change or reconnect. | partial | line 169 |
| Loads it for 'userId' and keeps it current (the 'emoji\_usage' event, and again after a reconnect); -> a function that stops and forgets it (logging out). | partial | line 182 |
| Closing the app (or a phone switching away) saves what's waiting. | missing | line 211 |

### `emoji/customEmojiContext.js`

**done** · 10 lines · The custom emoji you can use (Layout provides it): { guilds: [{ guild, emojis }] in your guild rail order, byId: Map(id -> emoji, each with its 'guild') }.

Verify: no test of its own; through `src/components/EmojiPicker.test.jsx`, `src/components/Layout.test.jsx`; on screen through `node e2e/emojisheets.mjs`, `node e2e/emojiusage.mjs`

### `spellcheck/personalDictionary.js`

**partial** · 149 lines · Your own words for the spellchecker ("Add to Dictionary"), following your account to every device: encrypted here with a key only your key pair derives (deriveDictionaryKey) and kept by the server as one envelope it can't read (server/dictionary.js).

Needs: `utils/api.js`, `utils/desktop.js`, `utils/ws-client.js`, `services/encryptionService.js`, `services/keyStore.js`

Native: `client/src/spelling/own_words.rs`, `synced.rs`, made and forgotten with the account in `app/src/home.rs`. `cargo test -p voicaw-client own_words` (with today's app), `node native/compare/correcting.mjs`

Verify: `npx vitest run src/spellcheck/personalDictionary.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the personal dictionary > loads, adds and removes words (any case), saving them encrypted | done | unit |
| the personal dictionary > pads what it saves, and only opens with the same account | done | unit |
| the personal dictionary > adds its change on top of a newer copy saved by another device | done | unit |
| the personal dictionary > takes your other devices' changes, and forgets it all on logging out | missing | unit |
| Kept on this device until the next change or reconnect. | done | line 108 |
| Loads it for 'userId' and keeps it current (the 'dictionary' event, and again after a reconnect); -> a function that stops and forgets it (logging out). | missing | line 115 |

### `spellcheck/dictionaries.js`

**done** · 14 lines · The Hunspell dictionaries the checker can use (wooorm's dictionary-\* packages, MIT and BSD), self-hosted with the app: fetched by the spellcheck worker the first time an editor needs one, never from a third party.

Verify: no test of its own; through `src/spellcheck/checker.test.js`


Native: the same files in `native/assets/dictionaries`, part of the program.

### `spellcheck/checker.js`

**partial** · 143 lines · Our spellchecker, as the page sees it: 'misspelled(word)' answers at once from what's known (true / false), or undefined while the worker (spellWorker.js) is asked; listeners hear when answers come in, the language changes or the personal dictionary does, so the editors (spellcheckPlugin.js) draw their underlines again.

Needs: `utils/spellcheck.js`, `spellcheck/personalDictionary.js`, `spellcheck/dictionaries.js`

Native: `app/src/spelling.rs`. Checking is quick enough to do at once, so nothing is batched or remembered. Choosing the language is there (`settings.spelling`), its page isn't (E).

Verify: `npx vitest run src/spellcheck/checker.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the spellchecker > answers once the engine has checked, in one batch, and tells listeners | missing | unit |
| the spellchecker > never flags a word in your dictionary, and suggests corrections | done | unit |
| the spellchecker > flags nothing when spellcheck is off | done | unit |
| Without a dictionary (offline the first time...) nothing is underlined. | missing | line 66 |
| Whether 'word' is misspelled: true / false, or undefined until the checker knows (listeners are told then). | missing | line 89 |

### `spellcheck/words.js`

**done** · 43 lines · Which words in a piece of text are spellchecked, with where they are.

Native: `client/src/spelling.rs` `words` and `word_beside`, checked by `native/vectors/spelling.mjs`.

Verify: `npx vitest run src/spellcheck/words.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| spellchecked words > finds words and where they are, apostrophes and accents included | done | unit |
| spellchecked words > leaves out links, mentions, emoji codes, digits, acronyms and mixed case | done | unit |
| spellchecked words > finds the word at an offset | done | unit |
| Letters (with accents), joined by apostrophes: don't, o’clock. | done | line 6 |
| The word at 'offset' in 'text' (inside it or just after it), or null: what a right-click in a plain text box is on. | done | line 38 |

### `spellcheck/spellcheckPlugin.js`

**partial** · 130 lines · Our spellcheck's red underlines in a ProseMirror editor (the message box and the document editor): every paragraph's words (spellcheck/words.js) are asked of the checker a moment after a change, and the misspelled ones decorated.

Needs: `utils/spellcheck.js`, `spellcheck/checker.js`, `spellcheck/words.js`

Verify: `npx vitest run src/spellcheck/spellcheckPlugin.test.js`

Native: `client/src/spelling.rs` `Misspelled`, checked against today's box by `native/compare/spelling.mjs`. Not there: replacing a word from the right-click menu.

| Behaviour or edge case | Status | From |
|---|---|---|
| spellcheck underlines in an editor > finds the words of every paragraph, leaving out code and links | done | unit |
| spellcheck underlines in an editor > underlines misspelled words, and turns off the browser checker | done | unit |
| spellcheck underlines in an editor > leaves the browser's checker on when ours isn't the one checking | missing | unit |
| spellcheck underlines in an editor > waits for a word being typed to be finished | done | unit |
| spellcheck underlines in an editor > finds the word right-clicked, and replaces it with a suggestion | missing | unit |
| Still being typed: not until it's finished (unless it was already underlined). | done | line 55 |

### `emoji/emojiAutocomplete.js`

**partial** · 65 lines · The ":shortcode" autocomplete of the message editors (the message box and editing a message in place), like Discord's.

Needs: `emoji/customEmoji.js`, `emoji/emojiUsage.js`

Native: `client/src/suggestions.rs`, `MessageBox::name_to_emoji`, without guilds' own emoji. `node native/compare/suggesting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| ":smi" right after a space/bracket or at the start (so not "12:30" or "https://"). | partial | line 7 |
| The ":smi" being typed before the cursor, or null. | partial | line 17 |
| Typing the closing colon of a known :shortcode: turns it into the emoji (like Discord): a standard one, else a custom emoji of that name. | done | line 38 |
| After this edit has finished (and not in the middle of a keyboard's composition). | partial | line 58 |

### `emoji/quickReactions.js`

**partial** · 47 lines · Only when fewer than 'count' emoji have been reacted with yet, after them.

Needs: `emoji/customEmoji.js`, `emoji/emojiIndex.js`, `emoji/emojiUsage.js`

Native: `Used::quick`, `Used::reacted`. `node native/compare/reacting.mjs`.

Verify: `npx vitest run src/emoji/quickReactions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| quickReactions > offers the defaults before anything has been reacted with | partial | unit |
| quickReactions > ignores emoji used anywhere but reactions | partial | unit |
| quickReactions > puts the most used first, topping up with the defaults | partial | unit |
| quickReactions > shows only your own once you have used enough | partial | unit |
| quickReactions > offers custom emoji you can use, skipping those you no longer can | partial | unit |
| quickReactions > uses your skin tone | partial | unit |
| recordReactionUse > counts standard emoji (any skin tone) and custom emoji | partial | unit |
| recordReactionUse > is also a use for Frequently Used, unless the picker already counted it | partial | unit |
| Usage ids looked at, so emoji that can't be offered (a guild you've left) don't let the defaults back in. | partial | line 8 |
| The reactions a message's actions offer in one tap (the mobile sheet, the right-click menu), the emoji the person reacts with most (custom ones from 'custom', the… | partial | line 12 |
| Counts the reaction 'text' you just added (a standard emoji or '&lt;:name:id>'), so the emoji you react with most come first. | partial | line 37 |

### `emoji/rehypeTwemoji.js`

**missing** · 76 lines · Rehype plugin (for react-markdown): replaces emoji characters in message text with Twemoji &lt;img class="emoji">, and custom emoji ('&lt;:name:id>') with their image ('data-custom-emoji' = the name, so a deleted one can fall back to ':name:').

Needs: `emoji/customEmoji.js`, `emoji/emojiIndex.js`

Verify: `npx vitest run src/emoji/rehypeTwemoji.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| rehypeTwemoji > renders emoji as self-hosted Twemoji images, keeping the text around them | missing | unit |
| rehypeTwemoji > leaves emoji inside code alone | done | unit |
| rehypeTwemoji > renders custom emoji as their images, marked with their name | done | unit |
| rehypeTwemoji > leaves text without emoji untouched | missing | unit |

### `hooks/useDictionarySync.js`

**partial** · 9 lines · Keeps the logged-in user's spellcheck dictionary loaded and current (Layout); forgotten on logging out.

Needs: `spellcheck/personalDictionary.js`

Native: `OwnWords::new` and `Spelling::set_words`, in `app/src/home.rs`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useEmojiUsageSync.js`

**missing** · 9 lines · Keeps the logged-in user's emoji usage (Frequently Used, skin tone) loaded and current (Layout); forgotten on logging out.

Needs: `emoji/emojiUsage.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `emoji/EmojiProvider.jsx`

**missing** · 21 lines · Loads the emoji data once for the whole app.

Needs: `emoji/emojiContext.js`, `emoji/emojiIndex.js`

Verify: no test of its own; through `src/App.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

### `spellcheck/rankSuggestions.js`

**done** · 33 lines · nspell lists its suggestions in no useful order ("wrold": wold before world).

Native: `rank` in `client/src/spelling.rs`, checked by `native/vectors/spelling.mjs`.

Verify: `npx vitest run src/spellcheck/rankSuggestions.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| spelling suggestions > come closest first: swapped letters, then same letters, then same length | done | unit |

### `spellcheck/spellWorker.js`

**done** · 34 lines · The spellchecker itself (nspell: Hunspell in JavaScript), off the main thread: reading a dictionary takes a moment.

Needs: `spellcheck/rankSuggestions.js`

Native: `Speller` in `client/src/spelling.rs`, off the window's thread.

Verify: by hand: nothing automatic covers it

## Phase 5: Shared pieces of interface

Icons, dialogs, menus, avatars, profile cards, pickers, gestures: what every screen is made of. Needs phases 1, 2, 3, 4.

### `components/Icon.jsx`

**partial** · 32 lines · A Font Awesome icon (an icon object from @fortawesome/free-solid-svg-icons), drawn as the same &lt;svg> as their FontAwesomeIcon, whose CSS (svg-inline--fa, fa-fw, fa-spin...) main.jsx loads.

Native: `app/src/ui.rs` `icon`, compared by eye with `native/compare/gallery.mjs`; spinning isn't there yet.


Verify: `npx vitest run src/components/Icon.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| Icon > draws every solid icon as FontAwesomeIcon does | missing | unit |
| Icon > takes the props the app uses as FontAwesomeIcon does | missing | unit |
| Icon > draws nothing without an icon | missing | unit |

### `components/guild/GuildIcon.jsx`

**done** · 22 lines · A guild's picture: its icon if it has one, otherwise its initials (like Discord).

Needs: `contexts.js`, `utils/guildDisplay.js`

Native: `app/src/guild_icon.rs`. `node native/compare/guilds.mjs`. One whose picture doesn't load shows its initials, as people's pictures do theirs; only that wasn't tried.

Verify: `node e2e/guildfolders.mjs`; no test of its own; through `src/components/DesktopTitleBar.test.jsx`, `src/components/EmojiPicker.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| error | img `.guild-icon` | 14 | partial | guildfolders.mjs |

### `utils/letterAvatar.js`

**missing** · 46 lines · The picture of someone without one: their username's first character on a colour picked from their user id (so it never changes, even when they rename).

Verify: `npx vitest run src/utils/letterAvatar.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| letterAvatar > draws the username's first character, upper-cased | missing | unit |
| letterAvatar > keeps a character outside the BMP whole | missing | unit |
| letterAvatar > escapes markup | missing | unit |
| letterAvatar > draws only the colour without a username | missing | unit |
| letterAvatar > picks the colour from the id alone | missing | unit |
| The first character, not the first UTF-16 unit (an emoji or accented letter stays whole). | missing | line 31 |

### `components/Avatar.jsx`

**missing** · 28 lines · Someone's profile picture: their current one from the profile store (utils/profiles), or, if they have none (or it won't load), their username's first letter on their own colour (utils/letterAvatar; deleted accounts and no user keep the plain default).

Needs: `utils/profiles.js`, `utils/letterAvatar.js`

Verify: no test of its own; through `src/components/BotModal.test.jsx`, `src/components/CommandComposer.test.jsx`; on screen through `node e2e/blockmenu.mjs`, `node e2e/login.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| error | img | 18 | missing | by hand |

### `components/guild/Modal.jsx`

**done** · 31 lines · A dialog over everything: 'title', content, and 'actions' (buttons) at the bottom.

Native: `app/src/dialog.rs`; `node native/compare/pieces.mjs`.

Needs: `i18n/index.js`

Verify: `node e2e/polls.mjs`, `node e2e/reactioncard.mjs`, `node e2e/share.mjs`, `node e2e/adminmenu.mjs` (and 37 more scripts that touch it); no test of its own; through `src/components/BotModal.test.jsx`, `src/components/EditHistoryDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown | div `.vc-dialog-backdrop` | 18 | done | compare/pieces.mjs |
| click | button “Close” | 22 | done | compare/pieces.mjs |
| key | `Escape` |  | done | compare/pieces.mjs |
| listens | `keydown` on window |  | done | compare/pieces.mjs |

### `hooks/useBackCloses.js`

**missing** · 59 lines · Something full screen that the back button (Android's especially) closes, like the image viewer (ImageViewerProvider): showing it adds a history entry marked 'mark', over the same URL and keeping the router's state, and leaving that entry closes it.

Needs: `utils/overlayHistory.js`

Verify: no test of its own; through `src/components/Composer.test.jsx`, `src/components/ContextMenu.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `popstate` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The same for something whose open state is kept elsewhere, like the message box's panels on a phone (emoji, the + panel) and the phone's menus: while 'open', an entry marked… | missing | line 37 |

### `components/ContextMenu.jsx`

**partial** · 256 lines · A right-click menu (desktop) or a long press's sheet (phone, 'sheet'): 'items' are { key, label, icon?, hint? (a line under it), danger?, disabled?, checked? (true/false: a choice, ticked when true), onSelect?, submenu?: { title, items } } or { separator: true }.

Native: `app/src/menu.rs` has all of the computer's; the rest below is the phone's sheet.

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `utils/menuPlacement.js`, `hooks/useBackCloses.js`

Verify: `npx vitest run src/components/ContextMenu.test.jsx`; `node e2e/channelmenu.mjs`, `node e2e/forward.mjs`, `node e2e/menuback.mjs`, `node e2e/menus.mjs` (and 19 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| keydown, contextmenu | div `.guild-menu` | 158 | done | menuback.mjs |
| mouseenter, click | button `.guild-menu-item` | 171 | done | categorymute.mjs |
| pointerdown, clickcapture, click, contextmenu | div `.action-sheet-backdrop` | 205 | n/a (phone) | channelmenu.mjs |
| click | div `.action-sheet` | 217 | n/a (phone) | channelmenu.mjs |
| click | button “Back” | 220 | n/a (phone) | unit |
| click | button `.action-sheet-item` | 230 | n/a (phone) | forward.mjs |
| key | `ArrowDown` |  | done | by hand |
| key | `ArrowUp` |  | done | by hand |
| key | `ArrowRight` |  | done | by hand |
| key | `ArrowLeft` |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `blur` on window |  | partial | written, not checked yet: needs another window |
| listens | `resize` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ContextMenu and Back > closes a phone's submenu, then the menu | n/a (phone) | unit |
| ContextMenu and Back > leaves history alone on a computer | n/a (phone) | unit |
| A click outside closes it (the sheet has its backdrop instead). | done | line 59 |
| Focused once it's placed (a hidden element can't take the focus). | done | line 135 |
| The phone's version: a sheet from the bottom, like a message's actions. | n/a (phone) | line 199 |
| A click only counts from a touch that started on the sheet (not the finger lifting from the long press that opened it). | n/a (phone) | line 201 |

### `components/guild/ConfirmDialog.jsx`

**done** · 44 lines · "Are you sure?": 'onConfirm' (async) runs on the red button; its error is shown here.

Native: `dialog::ask`; `node native/compare/pieces.mjs`.

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Friends.test.jsx`; on screen through `node e2e/moderation.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 31 | done | compare/pieces.mjs |
| click | button `.btn` | 32 | done | compare/pieces.mjs |

### `hooks/usePointerDrag.js`

**done** · 129 lines · A touch drag in progress anywhere, so the phone's pane swipe (useSwipePanes) leaves it alone.

Native: `app/src/channels/dragging.rs`, `app/src/rail/dragging.rs`. `node native/compare/channel-drag.mjs`, `node native/compare/rail.mjs`.

Verify: no test of its own; through `src/components/guild/ListChannelView.test.jsx`, `src/hooks/useChannelDrag.test.js`; on screen through `node e2e/lists.mjs`, `node e2e/tasklabels.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `click` on window |  | done | by hand |
| listens | `pointermove` on window |  | done | by hand |
| listens | `pointerup` on window |  | done | by hand |
| listens | `pointercancel` on window |  | n/a (phone) | by hand |
| listens | `touchmove` on window |  | n/a (phone) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The pointer side of dragging things around (useDragReorder builds a list on it): a mouse drag starts after moving a few pixels, a touch drag after holding still for a moment (so a… | done | line 11 |
| Moving after the hold (with a long press waiting): the drag starts here. | n/a (phone) | line 60 |
| Moving before the hold is up: it's a scroll, not a drag. | n/a (phone) | line 66 |
| The click that follows lifting the finger or mouse doesn't reach what was under it. | done | line 76 |

### `utils/imageCrop.js`

**done** · 57 lines · The cropper's maths (components/ImageCropper.jsx).

Native: `client/src/crop.rs`, with its tests. `node native/compare/groups.mjs`.

Verify: `npx vitest run src/utils/imageCrop.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| imageCrop > starts with the middle square of the picture filling the frame | done | unit |
| imageCrop > never leaves a gap in the frame, nor zooms out past filling it | done | unit |
| imageCrop > zooms around a point, keeping it over the same spot of the picture | done | unit |

### `components/ImageCropper.jsx`

**partial** · 194 lines · Before a profile picture, a bot's or webhook's picture, a guild icon or a group DM's picture is uploaded: the picked 'file' in a round frame, to drag into place and zoom (slider, wheel, pinch, or arrows and +/- on the frame).

Native: `app/src/cropper.rs`, `slider.rs`. `node native/compare/groups.mjs`. So far for groups; profiles (E5), guilds and bots use it later. Not tried: pinching, and a picture that can't be read.

Needs: `i18n/index.js`, `components/Icon.jsx`, `components/guild/Modal.jsx`, `utils/imageCrop.js`

Verify: `npx vitest run src/components/ImageCropper.test.jsx`; `node e2e/userprofile.mjs`, `node e2e/avatarcrop.mjs`, `node e2e/dmrail.mjs`, `node e2e/grouppictures.mjs` (and 2 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 139 | partial | unit |
| click | button “Apply” | 140 | done | unit |
| pointerdown, pointermove, pointerup, pointercancel, keydown | div “Image position: drag or use the arrow keys to move it, + and - to zoom” | 150 | done | by hand |
| load, error | img | 164 | partial | by hand |
| click | button “Zoom out” | 178 | done | by hand |
| change | range “Zoom” | 179 | done | unit |
| click | button “Zoom in” | 186 | done | by hand |
| key | `+` |  | done | by hand |
| key | `=` |  | partial | by hand |
| key | `-` |  | done | by hand |
| listens | `keydown` on window |  | done | unit |
| listens | `wheel` on el |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ImageCropper > waits for the picture before Apply | partial | unit |
| ImageCropper > applies the zoomed and moved square | done | unit |
| ImageCropper > closes on Escape before anything it opened over sees it | done | unit |
| the picture's { width, height } once loaded | done | line 18 |
| Changes the view from the latest one: several pointer or wheel events can arrive before the next render (a pinch moves both fingers at once), and each builds on the one before. | partial | line 25 |
| Escape closes only this, not what it opened over (Guild Settings, Settings): caught first. | done | line 35 |
| The wheel listener can't be passive (it stops the page scrolling), so not React's. | n/a | line 48 |

### `services/gifService.js`

**partial** · 30 lines · GIFs from Klipy, through our server (server/routes/gifs.js), which keeps the API key.

Native: `native/client/src/gifs.rs`. `node native/compare/gifs.mjs`.

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/GifPicker.test.jsx`; on screen through `node e2e/embedprivacy.mjs`, `node e2e/gifs.mjs`

### `components/GifPicker.jsx`

**partial** · 255 lines · The privacy warning was accepted since the app was opened (see GifPicker).

Native: `native/app/src/gif_picker.rs`, `native/client/src/gifs.rs`. `node native/compare/gifs.mjs`.

Needs: `i18n/index.js`, `utils/privacy.js`, `utils/errors.js`, `components/Icon.jsx`, `services/gifService.js`

Verify: `npx vitest run src/components/GifPicker.test.jsx`; `node e2e/embedprivacy.mjs`, `node e2e/gifs.mjs`, `node e2e/emojisheets.mjs`, `node e2e/pickerswipe.mjs` (and 1 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, mousedown | button “GIF” | 106 | partial | unit |
| click, mousedown | button “Remove from favourites / Add to favourites” | 116 | partial | unit |
| click, mousedown | button `.view` | 179 | partial | unit |
| scroll | div `.emoji-picker-scroll` | 193 | partial | emojisheets.mjs |
| click, mousedown | button “Show GIFs anyway” | 241 | partial | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| GIFs tab > warns before loading previews when Settings → Privacy says not to show GIFs | partial | unit |
| GIFs tab > only exists when the server has GIFs set up | partial | unit |
| GIFs tab > shows trending, searches, and sends the picked GIF | partial | unit |
| GIFs tab > focuses the search box on switching tab | partial | unit |
| GIFs tab > searches with the shared search box | partial | unit |
| GIFs tab > opens on Emoji again after closing on GIFs | partial | unit |
| GIFs tab > keeps favourites | partial | unit |
| Optimistic; put it back as it was if the server says no. | partial | line 43 |
| Masonry: each GIF goes into the column that's shortest so far, so pages can be appended without anything above moving. | partial | line 90 |
| The GIFs and their tabs, once they may be shown (GifPicker). | partial | line 130 |
| A short first page may not fill the box, so there'd be nothing to scroll. | partial | line 157 |
| The emoji picker's GIFs tab (Klipy). 'query' is the picker's search box. | partial | line 221 |

### `hooks/useSheetDrag.js`

**missing** · 120 lines · The scrollable element (between 'el' and 'stop') a touch on 'el' would scroll, if any.

Verify: no test of its own; through `src/components/AttachPanel.test.jsx`, `src/components/EmojiPicker.test.jsx`; on screen through `node e2e/attachpanel.mjs`, `node e2e/draftviewer.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `touchstart` on sheet |  | missing | by hand |
| listens | `touchmove` on sheet |  | missing | by hand |
| listens | `touchend` on sheet |  | missing | by hand |
| listens | `touchcancel` on sheet |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A bottom sheet the finger drags between its normal height ('collapsedHeight') and full screen (the mobile emoji panel). | missing | line 18 |

### `components/EmojiPicker.jsx`

**partial** · 557 lines · '?kbdebug' in the URL shows the keyboard/viewport numbers during mobile emoji search.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `components/guild/GuildIcon.jsx`, `emoji/customEmoji.js`, `emoji/emojiContext.js`, `emoji/emojiSheets.js`, `emoji/emojiIndex.js`, `emoji/emojiUsage.js`, `emoji/customEmojiContext.js`, `components/GifPicker.jsx`, `utils/useVisualViewport.js` and 2 more

Native: `app/src/emoji_picker.rs`. `node native/compare/picking.mjs`.

Verify: `npx vitest run src/components/EmojiPicker.test.jsx src/components/EmojiPicker.lazy.test.jsx`; `node e2e/emojisheets.mjs`, `node e2e/emojiusage.mjs`, `node e2e/pickerswipe.mjs`, `node e2e/emoji.mjs` (and 16 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| load | img `.src` | 60 | missing | unit |
| click, mousedown, mouseenter, focus | button `.emoji-picker-item` | 110 | partial | emojisheets.mjs |
| click, mousedown, mouseenter, focus | button `.emoji-picker-item` | 130 | missing | emojisheets.mjs |
| click | button “Shrink picker / Expand picker” | 391 | n/a (phone) | pickerswipe.mjs |
| click | button `.id` | 402 | missing | unit |
| click | button “Close search” | 417 | n/a (phone) | pickerswipe.mjs |
| change, keydown, pointerdown, focus, blur | search “Search GIFs / Search emoji” | 421 | partial | unit |
| click | button “Skin tone” | 439 | partial | unit |
| click | button “Skin tone {{number}}” | 451 | partial | by hand |
| click | button | 477 | partial | by hand |
| key | `Enter` |  | partial | unit |
| listens | `mousedown` on document |  | partial | by hand |
| listens | `keydown` on document |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| EmojiPicker > shows emoji by category from the Twemoji sprite sheets | partial | unit |
| EmojiPicker > with a category (a voice region's flag), shows and searches only that one | missing | unit |
| EmojiPicker > draws the first emoji at once and the rest over the next frames; a category jumped to at once | partial | unit |
| EmojiPicker > uses the skin tone sheet for the chosen tone | partial | unit |
| EmojiPicker > searches | partial | unit |
| EmojiPicker > inserts the emoji and closes; shift+click keeps it open | partial | unit |
| EmojiPicker > applies and remembers the skin tone | partial | unit |
| EmojiPicker > shows frequently used emoji first | partial | unit |
| EmojiPicker > shows the hovered emoji's :shortcode: (not its full name) | partial | unit |
| EmojiPicker > closes on Escape and on clicking outside | partial | unit |
| EmojiPicker > Enter in the search box picks the top result | partial | unit |
| EmojiPicker custom emoji > puts each guild's emoji after Frequently Used and before the standard ones, in rail order | done | unit |
| EmojiPicker custom emoji > picks a custom emoji as &lt;:name:id> and remembers it | done | unit |
| EmojiPicker custom emoji > finds custom emoji first when searching | done | unit |
| EmojiPicker image loading > only loads custom emoji images once they come near the visible area | done | unit |
| Custom emoji images only load once they're within a screen of the picker's visible area. | done | line 23 |
| An emoji &lt;img> that stays invisible until its picture has loaded, and if it fails: browsers draw a broken-image icon and the alt text meanwhile, which flashed across the picker. | missing | line 54 |
| A standard emoji: its cell of a sprite sheet (emojiSheets.js), so a whole category shows at once, or its own SVG if it isn't on one. | partial | line 71 |
| Without IntersectionObserver (old browsers, tests) fall back to the browser's lazy loading. | n/a (browser) | line 93 |
| Memoised (as CustomEmojiButton), so drawing more of the grid, or hovering, doesn't redraw every button already there. | n/a (browser) | line 105 |
| While searching on mobile, don't let the tap take focus from the search box: the blur would shrink the picker mid-tap and the tap could land on a different emoji. | n/a (phone) | line 114 |
| Discord-style picker: search, categories, frequently used, skin tone. | partial | line 145 |
| Docked only: full-screen search mode (keyboard open). | n/a (phone) | line 184 |
| Chromium: exact keyboard geometry (see utils/virtualKeyboard.js); others: visual viewport. | n/a (phone) | line 189 |
| Docked only: pulled up to full screen. | n/a (phone) | line 192 |
| Never leave the keyboard overlaying the page once the picker is gone. | n/a (phone) | line 202 |
| Opening draws the first FIRST\_DRAWN emoji, then DRAWN\_PER\_FRAME more after each frame: all ~1,900 at once held a phone up for half a second before the picker showed. | n/a (phone) | line 241 |
| The keyboard went away (search box lost focus, or e.g. Android's back button closed the keyboard while the box kept focus): back to the docked size, keeping the results. | n/a (phone) | line 265 |
| GIFs: Enter just puts the keyboard away (the results are already showing). | n/a (phone) | line 322 |
| The keyboard overlays the page, so the picker fills the whole screen and runs on under the keyboard; only its content stops at the keyboard's reported top. | n/a (phone) | line 355 |
| Docked: tapping the box opens the keyboard (a real tap, so iOS allows it) and goes full screen. | n/a (phone) | line 430 |
| Holds the docked panel's place while it's lifted out (full screen or being dragged), so the chat above doesn't jump. | n/a (phone) | line 550 |

### `hooks/useLongPress.js`

**missing** · 69 lines · A finger drifting further than this is scrolling, not holding.

Verify: `npx vitest run src/hooks/useLongPress.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `scroll` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| useLongPress > fires after holding still, and swallows the click that ends it | missing | unit |
| useLongPress > is cancelled by lifting early or scrolling | missing | unit |
| useLongPress > is cancelled by the page scrolling, even without touchmoves (the browser holds them back) | missing | unit |
| useLongPress > suppresses the browser menu, and does nothing when disabled | missing | unit |
| Touch-and-hold on an element: returns props to spread on it. | missing | line 7 |
| Stable, so the scroll listener added by one render is removed by any later one. | missing | line 19 |
| Once the browser takes the touch over for scrolling it may hold back touchmoves (more so on a busy phone), so any scroll cancels too (scroll events don't bubble: capture). | missing | line 45 |
| Android fires this on a long press; the message menu replaces it. | missing | line 57 |

### `components/ReactionsDialog.jsx`

**partial** · 82 lines · Who reacted with what, as PollVoters for a poll: a tab per emoji (with its count), starting on 'initialEmoji', and the people who reacted with the chosen one.

Imports in a circle with `components/MessageReactions.jsx`: port together.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `emoji/emojiContext.js`, `utils/reactions.js`, `components/MessageReactions.jsx`

Native: `app/src/messages/reacted.rs`. `node native/compare/reacting.mjs`.

Verify: `node e2e/polls.mjs`, `node e2e/hiddenpolls.mjs`, `node e2e/reactioncard.mjs`; no test of its own; through `src/components/MessageReactions.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “{{emoji}}: {{count}} reactions” | 36 | partial | by hand |
| click | button “Remove your reaction” | 63 | partial | reactioncard.mjs |

### `components/MessageReactions.jsx`

**partial** · 248 lines · A reaction's emoji: Unicode (as Twemoji), or a custom emoji's image (':name:' if deleted).

Imports in a circle with `components/ReactionsDialog.jsx`: port together.

Needs: `contexts.js`, `i18n/index.js`, `emoji/customEmoji.js`, `emoji/emojiContext.js`, `emoji/emojiIndex.js`, `utils/reactions.js`, `hooks/useLongPress.js`, `components/ReactionsDialog.jsx`

Native: `app/src/messages/reactions.rs`. `node native/compare/reacting.mjs`.

Verify: `npx vitest run src/components/MessageReactions.test.jsx`; `node e2e/docs.mjs`, `node e2e/reactioncard.mjs`, `node e2e/frequentreactions.mjs`, `node e2e/messagemenu.mjs` (and 4 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| error | img `.emoji` | 23 | missing | unit |
| mouseenter, mouseleave, click | button `.reaction-card` | 74 | partial | unit |
| touchstart, touchend, clickcapture, touchcancel | div `.message-reactions` | 155 | n/a (phone) | reactioncard.mjs |
| pointerenter, pointerleave, click | button “{{emoji}} {{number}}, reacted by {{names}}” | 190 | partial | by hand |
| mousedown, click | button “Add reaction” | 208 | partial | by hand |
| contextmenu, click | span | 222 | partial | by hand |
| touchstart, touchend, contextmenu, click | span | 234 | n/a (phone) | by hand |
| listens | `scroll` on window |  | partial | by hand |
| listens | `resize` on window |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageReactions > hovering a chip shows who reacted, naming three and counting the rest | partial | unit |
| MessageReactions > names everyone when there are three or fewer, and hides the card after leaving | partial | unit |
| MessageReactions > doesn't show the card for touches | n/a (phone) | unit |
| MessageReactions > clicking the card opens every reaction, by emoji, and takes your own back | partial | unit |
| MessageReactions > someone else's chip can't be tapped without permission to react, but still shows who reacted | missing | unit |
| MessageReactions > on a phone, holding a chip opens the breakdown instead of the message actions | n/a (phone) | unit |
| MessageReactions > the breakdown closes itself when the last reaction goes | partial | unit |
| How many people the hover card names before "and N others". | partial | line 30 |
| Hovering a chip this long shows its card; leaving the chip (or the card) hides it after HIDE\_MS, so the pointer can cross the gap onto the card to click it. | partial | line 32 |
| "Otto, Harry and Isaac", names bold; "Otto, Harry, Isaac" when 'more' follow ("and 275 others"). | partial | line 39 |
| Discord's card over a hovered reaction: the emoji big, and ":pog: reacted by Otto, Harry, Isaac and 275 others". | partial | line 50 |
| Discord-style reaction chips under a message: tap one to add or remove your own, '+' to pick another. | partial | line 94 |
| From one chip straight to the next, the card follows at once. | partial | line 144 |
| not the message's own click handling | partial | line 152 |
| Holding a chip is about the reaction, not the message: the row's own long press (the action sheet) mustn't start too. | n/a (phone) | line 158 |
| Lifting the finger after a hold mustn't send the mouse events that follow a tap: they'd land on the breakdown's backdrop, which closes it. | n/a (phone) | line 166 |
| Only the row's own clicks (the tap ending a hold): not those in the portalled breakdown, which React passes through here too. | n/a (phone) | line 175 |
| Not 'disabled': it still shows who reacted when hovered or held. | partial | line 197 |
| Keep the open picker's outside-click handler from closing it before this toggles it. | partial | line 213 |
| Portalled out of the message, but React still passes their events up to it: a long press or right-click in them mustn't open the message's actions. | n/a (phone) | line 219 |

### `components/ProfileBanner.jsx`

**done** · 25 lines · The banner across the top of someone's profile card and profile: their banner picture (server/avatars.js), else their banner colour, else the app's soft accent.

Needs: `utils/profiles.js`, `utils/permissions.js`

Native: `banner` in `app/src/card/mod.rs`. `node native/compare/card.mjs`. On profiles with E5.

Verify: no test of its own; through `src/components/UserProfile.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/userprofile.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| error | img | 20 | done | by hand |

### `components/ImportedMessage.jsx`

**missing** · 99 lines · Messages from a history import (docs/guilds.md, History imports; the server adds 'imported' to each, server/guildImports.js decorateImported).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `components/MessageReactions.jsx`, `components/ProfileBanner.jsx`

Verify: `node e2e/history-import.mjs`, `node e2e/userprofile.mjs`, `node e2e/docs.mjs`, `node e2e/groupcard.mjs` (and 4 more scripts that touch it); no test of its own; through `src/components/InteractionNotes.test.jsx`, `src/components/MessageList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | span `.import-tag` | 28 | missing | history-import.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| The tag after the author's name, with the note (on hover, or a tap on a phone). | missing | line 15 |
| The archive's reactions: read-only chips with their counts, whose names (members' as they are now, the rest as the archive had them) show on hover. | missing | line 76 |

### `utils/safetyDialogs.js`

**partial** · 54 lines · Block / Unblock and Report in right-click menus (a person, a webhook), like Discord's.

Needs: `i18n/index.js`, `utils/blocks.js`

Native: `app/src/safety.rs`. `node native/compare/menu.mjs`. Webhooks come with E3.

Verify: no test of its own; through `src/components/DmMenu.test.jsx`, `src/components/PageMenus.test.jsx`; on screen through `node e2e/moderation.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Unblock” |  | done | by hand |
| menu item | “Block” |  | done | by hand |
| menu item | “Report” |  | done | by hand |
| menu item | “Unblock Webhook” |  | missing | by hand |
| menu item | “Block Webhook” |  | missing | by hand |

### `utils/personMenu.js`

**partial** · 118 lines · One menu for a person, wherever they're shown (a guild's member list, a message's picture or name, a mention...): right-clicked on a computer (PageMenus), held on a phone (a sheet, opened with openPersonMenu).

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/copyId.js`, `utils/permissions.js`, `utils/blocks.js`, `utils/safetyDialogs.js`, `utils/friends.js`, `utils/adminUsers.js`

Native: `app/src/person_menu.rs`: on the Friends page, in lists of members, and on people in messages. `node native/compare/friends.mjs`, `node native/compare/members.mjs`, `node native/compare/card.mjs`. Admins' items with E5.

Verify: `npx vitest run src/utils/personMenu.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Remove Friend” |  | done | unit |
| menu item | “Cancel Friend Request” |  | done | unit |
| menu item | “Accept Friend Request” |  | done | unit |
| menu item | “Add Friend” |  | done | unit |
| menu item | “Make Owner” |  | done | unit |
| menu item | “Kick” |  | done | unit |
| menu item | “Ban” |  | done | unit |
| menu item | “Lift Suspension” |  | missing | unit |
| menu item | “Remove Admin” |  | missing | unit |
| menu item | “Make Admin” |  | missing | unit |
| menu item | “Suspend Account” |  | missing | unit |
| menu item | “Message” |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| personMenuItems > outside a guild: Message, Add Friend, Block, Report, Copy User ID | done | unit |
| personMenuItems > only Copy User ID on yourself | done | unit |
| personMenuItems > in a guild, Kick and Ban over people you outrank, with the permissions; Make Owner for the owner | done | unit |
| personMenuItems > asks before kicking, banning, making owner or unfriending (SafetyDialogs) | done | unit |
| personMenuItems > the friend item follows the friendship; none for bots or blocked people | done | unit |
| personMenuItems > Message opens the conversation (Layout says how) | done | unit |
| personMenuItems > global admins: Make Admin and Suspend Account, Remove Admin on an admin, Lift Suspension on someone suspended | missing | unit |
| personMenuItems > none of that for anyone who isn't an admin | missing | unit |
| Opening the menu from code, as a sheet (a long press on a phone); PageMenus draws it. | missing | line 33 |
| Make Owner (the owner, not to a bot), Kick and Ban (with the permission, over someone you outrank), for a member of the guild open now. | missing | line 61 |
| For global admins (utils/adminUsers.js), on a person (not a bot or a deleted account): Make Admin and Suspend Account, Remove Admin on an admin (who can't be suspended), only Lift… | missing | line 85 |

### `components/StatusIcon.jsx`

**done** · 18 lines · Someone's online status on the corner of their picture: a diamond coloured by the status (online, idle, offline), or a phone when they're only active on a phone.

Needs: `utils/presence.js`, `components/Icon.jsx`

Verify: `node e2e/dmheader.mjs`, `node e2e/presence.mjs`; no test of its own; through `src/components/Dm.test.jsx`, `src/components/DmSidebar.test.jsx`

### `components/CustomStatus.jsx`

**done** · 18 lines · Someone's custom status: its emoji (Unicode or a guild's custom one, server/profiles.js) then its text, either of which may be missing; nothing without both.

Needs: `components/MessageReactions.jsx`

Verify: `node e2e/statusemoji.mjs`; no test of its own; through `src/components/DmSidebar.test.jsx`, `src/components/Friends.test.jsx`

### `hooks/useVoiceStreams.js`

**missing** · 10 lines · Re-renders when someone starts or stops sharing their screen in guild voice; returns 'streamOf(userId)' (utils/voiceStreams.js).

Needs: `utils/voiceStreams.js`

Verify: no test of its own; through `src/components/Activities.test.jsx`; on screen through `node e2e/richpresence.mjs`, `node e2e/voicestream.mjs`

### `components/ActivityLine.jsx`

**partial** · 42 lines · One line about what someone's doing ("🎮 Playing \*\*Hades\*\*", its kind's icon first), from their latest activity (Rich Presence, utils/activities.js); a bot's custom status is just its text, and so is the artist or song a music player chose to show instead (activityStatusText).

Needs: `i18n/index.js`, `utils/activities.js`, `components/Icon.jsx`, `hooks/useActivities.js`, `hooks/useVoiceStreams.js`

Verify: no test of its own; through `src/components/DmSidebar.test.jsx`, `src/components/Friends.test.jsx`; on screen through `node e2e/notes.mjs`, `node e2e/friends.mjs`

### `components/voice/UserAvatar.jsx`

**done** · 9 lines · A user's profile picture (the default one if they have none), round.

Needs: `components/Avatar.jsx`

Native: `app/src/calling/face.rs`.

Verify: `node e2e/calls.mjs`, `node e2e/groups.mjs`, `node e2e/halloween.mjs`, `node e2e/streamwatchers.mjs` (and 2 more scripts that touch it); no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/group/GroupMembers.test.jsx`

### `components/ErrorState.jsx`

**partial** · 121 lines · The error components (Errors in docs/client.md).

Native: `app/src/failed.rs`, `ui::trouble`. `node native/compare/pieces.mjs`.

Needs: `contexts.js`, `i18n/index.js`, `utils/connection.js`, `utils/errors.js`, `components/Icon.jsx`

Verify: `npx vitest run src/components/ErrorState.test.jsx`; `node e2e/errors.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.error-state-button` | 67 | done | errors.mjs |
| click | button `.error-state-link` | 73 | done | errors.mjs |
| click | button | 82 | done | by hand |
| click | button “Try again” | 100 | done | unit |
| menu item | “Try again” |  | done | unit |
| menu item | “Log out and back in” |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ErrorState > says what failed in words, never axios's, with Try again and Details | done | unit |
| ErrorState > offers to log out and back in when this device has no keys | missing | unit |
| ErrorState > tries again by itself once Voicaw answers again, after failing for want of it | done | unit |
| InlineError and FormError > show the reason, Try again only when it can help | done | unit |
| toasts > show, retry and go by themselves | done | unit |
| toasts > aren't shown for a lost connection while the strip already says so | done | unit |
| ConnectionStrip > shows after a moment without the connection, counting down, and goes once back | done | unit |
| ConnectionStrip > doesn't flash for a moment's reconnect | done | unit |
| Tries again by itself once Voicaw can be reached again, if it failed for want of it. | done | line 13 |
| A whole pane that couldn't load (a chat, a thread's list...): what failed, why, Try again, and Details (status, request, time) to copy into a bug report. | done | line 23 |
| A form that didn't go through: what didn't happen ('title', optional) and why. | done | line 107 |

### `utils/pictureData.js`

**partial** · 60 lines · Pictures sent as data: URIs (Discord's way, for webhooks and bots), shrunk in the browser first so the request stays small (nginx takes 1 MB; the server makes them 256×256 anyway).

Native: `app/src/cropper.rs` (`Cut`). `node native/compare/groups.mjs`. A webhook's: `node native/compare/webhooks.mjs <folder> all`. Those of bots, which aren't cut out, come with bots (E).

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`, `src/components/guild/ChannelWebhooks.test.jsx`; on screen through `node e2e/login.mjs`, `node e2e/avatarcrop.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| What the server takes before shrinking (avatarImage.js). | done | line 4 |
| What 'crop' of the picture looks like, as a blob URL at most 256 px across (a preview before saving; the server makes the real one, animated if the picture is). | done | line 36 |
| The crop drawn on a canvas at most 'max' px across (never enlarged), as a data: URI. | done | line 49 |

### `components/guild/ChannelIcon.jsx`

**done** · 18 lines · # for a text channel, a speaker for voice, a checklist for a list, a page for documents; a private one gets a small lock (like Discord).

Needs: `i18n/index.js`, `components/Icon.jsx`

Native: `app/src/channels.rs`. `node native/compare/channels.mjs`.

Verify: `node e2e/roles.mjs`; no test of its own; through `src/components/MessageList.test.jsx`, `src/components/ShareDialog.test.jsx`

### `utils/userProfile.js`

**missing** · 17 lines · Opening someone's full profile (components/UserProfile.jsx) from anywhere: their picture or names on a profile card (ProfileCard), a mutual friend in another profile.

Verify: no test of its own; through `src/components/MessageList.test.jsx`, `src/components/Settings.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

### `hooks/useProfileCard.js`

**partial** · 44 lines · Someone's picture in voice (the channel list's voice members, a voice channel's tiles, a call) opens their profile card (ProfilePopover) beside it, as a name or picture in chat does; on a phone, their full profile (UserProfile).

Needs: `contexts.js`, `i18n/index.js`, `utils/userProfile.js`

Native: `picture` in `app/src/calling/in_voice.rs`, for the channel list and a voice channel's tiles. `node native/compare/voice-page.mjs`. From calls with E5.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/guild/VoiceChannelMembers.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

### `components/Activities.jsx`

**partial** · 92 lines · What someone's doing, as the profile card shows it (Discord's "Playing a game"): for each activity a heading, the game's picture (without one, its kind's icon: a gamepad, a note...), its name, what the game says (details; state with the party size) and the time played or left, ticking; a music player's playing / paused on the picture's corner (as Discord's small picture).

Needs: `contexts.js`, `i18n/index.js`, `utils/activities.js`, `components/Icon.jsx`, `hooks/useActivities.js`, `hooks/useVoiceStreams.js`

Native: `app/src/card/doing.rs`; the line in lists is `doing_now` in `app/src/presence.rs`. `node native/compare/card.mjs`. What this computer itself does comes with the rest of Rich Presence.

Verify: `npx vitest run src/components/Activities.test.jsx`; `node e2e/richpresence.mjs`, `node e2e/voicestream.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| activities (utils/activities.js) > keeps a snapshot, then changes | missing | unit |
| activities (utils/activities.js) > words each kind, with a time and party size | missing | unit |
| showing activities > draws one line for lists, and nothing without an activity | done | unit |
| showing activities > draws the profile card's section, with its kind's icon without a picture | done | unit |
| showing activities > puts a music player's playing / paused on the picture's corner | done | unit |
| streaming in guild voice (utils/voiceStreams.js) > follows the guild list, layouts and voice events | done | unit |
| streaming in guild voice (utils/voiceStreams.js) > comes first in the line and on the card, linking to the channel | done | unit |

### `components/ProfileCard.jsx`

**partial** · 65 lines · The top of someone's profile: their banner (ProfileBanner), picture (with online status), display name (in 'color', e.g. a guild role's), @username, their status or last seen, custom status (with its emoji), what they're playing (Activities) and bio.

Needs: `i18n/index.js`, `utils/presence.js`, `utils/profiles.js`, `components/Avatar.jsx`, `components/ProfileBanner.jsx`, `hooks/usePresence.js`, `components/StatusIcon.jsx`, `components/CustomStatus.jsx`, `utils/userProfile.js`, `components/Activities.jsx`

Native: `app/src/card/mod.rs`. `node native/compare/card.mjs`. Its picture and names open the full profile once that is there (E5).

Verify: `node e2e/presence.mjs`, `node e2e/statusemoji.mjs`; no test of its own; through `src/components/ProfilePopover.test.jsx`, `src/components/group/GroupMembers.test.jsx`

### `components/guild/MemberLevel.jsx`

**done** · 100 lines · The member card's level (guild with levels on): their level and rank, how far into it they are (unless the guild counts levels only), and with Manage Levels a form to set or add to their level or XP.

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/levels.js`

Native: `app/src/card/member.rs`. `node native/compare/card.mjs`.

Verify: `node e2e/levels.mjs`; no test of its own; through `src/components/ProfilePopover.test.jsx`, `src/components/guild/MemberList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Change” | 61 | done | levels.mjs |
| submit | form “Change {{name}}'s {{what}}” | 73 | done | by hand |
| change | select “Change” | 74 | done | levels.mjs |
| change | input “Amount” | 78 | done | levels.mjs |
| change | select “Amount” | 87 | done | levels.mjs |
| click | button “Cancel” | 93 | done | by hand |

### `components/guild/MemberCard.jsx`

**partial** · 159 lines · A guild member's card, inside a floating box (the member list's, or ProfilePopover's from a name or picture in a guild's chat): their profile, when they joined, their level (levels on), their roles (added and removed by people who manage roles, for roles below their own; + opens the roles to add with a search box, focused, Enter adding the first) and the channel's bots' user commands as Apps ('userApps', run with…

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/commandOptions.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/permissions.js`, `utils/levels.js`, `components/ProfileCard.jsx`, `components/guild/MemberLevel.jsx`

Native: `app/src/card/member.rs`, `app/src/card/apps.rs`. `node native/compare/card.mjs`, `node native/compare/commands.mjs`.

Verify: `node e2e/membermenu.mjs`, `node e2e/groupcard.mjs`, `node e2e/roles.mjs`; no test of its own; through `src/components/ProfilePopover.test.jsx`, `src/components/guild/MemberList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Remove {{name}}” | 61 | done | by hand |
| click | button “Add role” | 74 | done | membermenu.mjs |
| change, keydown | search “Search roles” | 91 | done | by hand |
| click | button | 113 | done | by hand |
| click | button `.btn` | 136 | done | by hand |
| key | `Enter` |  | done | by hand |
| key | `Escape` |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A bot's own role (server/bots.js) stays with its bot: never given or taken here. | done | line 42 |

### `components/WebhookCard.jsx`

**done** · 38 lines · A webhook's card (ProfilePopover, from a webhook message's name or picture): the picture and name that message was sent with, its APP tag and what a webhook is.

Needs: `i18n/index.js`, `components/ProfileBanner.jsx`

Native: `Card::webhook` in `app/src/card/mod.rs`. `node native/compare/card.mjs`.

Verify: `node e2e/userprofile.mjs`, `node e2e/groupcard.mjs`, `node e2e/profilecards.mjs`; no test of its own; through `src/components/ProfilePopover.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| error | img | 18 | done | by hand |

### `components/ProfilePopover.jsx`

**partial** · 71 lines · Someone's card floating by what was clicked (a name or avatar in chat), kept on screen (and placed again as it grows); closes on a click elsewhere or Escape.

Needs: `contexts.js`, `i18n/index.js`, `components/ImportedMessage.jsx`, `components/ProfileCard.jsx`, `components/guild/MemberCard.jsx`, `components/WebhookCard.jsx`

Native: `app/src/card/mod.rs`, hosted by `app/src/frame.rs`. `node native/compare/card.mjs`. An archive's author comes with importing history.

Verify: `npx vitest run src/components/ProfilePopover.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ProfilePopover > shows a guild member the member list's card: roles, and + for those you outrank | done | unit |
| ProfilePopover > shows only the profile outside guilds, and for someone not in the guild | done | unit |
| Beside what was clicked (below it if there's no room), within the window. | done | line 26 |

### `hooks/useAttachmentSrc.js`

**missing** · 31 lines · What to put in an &lt;img src> for 'url': an encrypted upload's decrypted copy (a blob URL, null while it loads), or any other URL as it is.

Needs: `services/attachmentCrypto.js`, `services/attachmentCache.js`

Verify: no test of its own; through `src/components/documents/DocChannelView.test.jsx`, `src/components/events/EventEditor.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/filedrop.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Until the effect catches up with a new url, nothing (not the previous image). | missing | line 27 |

### `utils/imageLink.js`

**partial** · 62 lines · Open Image in the desktop app (imageActions.js) opens an encrypted attachment in the browser.

Needs: `utils/guildDisplay.js`

Native: `place` in `native/app/src/talk/mod.rs` makes the link. `node native/compare/viewer.mjs`. Reading one is the web app's.

Verify: `npx vitest run src/utils/imageLink.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| links to pictures in chats > names the chat, message, file and account, never the key, and replaces an earlier link | done | unit |
| links to pictures in chats > has none for a picture outside a chat, a plain one, or without an account | done | unit |
| links to pictures in chats > reads a link back, refusing ids that aren't numbers | n/a (browser) | unit |
| links to pictures in chats > finds where a picture is from the page: its chat and message | done | unit |
| The web app's link to 'item' (a gallery item with 'meta' and 'place') for account 'userId', opened from the page at 'location'; null when it isn't an encrypted attachment in a… | done | line 32 |
| The query without the picture's parameters (once it's been opened, or not wanted). | n/a (browser) | line 55 |

### `utils/imageGallery.js`

**partial** · 71 lines · Which images the viewer can step through: the ones in the same message.

Needs: `services/attachmentCrypto.js`, `services/attachmentCache.js`, `utils/imageLink.js`

Native: `MessageText::gallery`, `Shot` and `Gallery` in `native/app/src/pictures`. `node native/compare/viewer.mjs`. Documents' pictures come with them.

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageFiles.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The URL to display, synchronously when there is one already. | done | line 49 |
| Resolves to the URL to display (decrypting it if needed); with 'preview', its thumbnail if it has one (or the file, if the thumbnail fails). | done | line 57 |
| The gallery item for a picture known only by its URL (a document's cover, or an image in the document editor): an encrypted upload of ours, or another site's. | missing | line 65 |

### `components/MediaCover.jsx`

**partial** · 25 lines · Media behind a cover (hooks/useMediaCover.js): blurred, with 'label' ("Spoiler" or "NSFW") over it, until clicked (or Enter); then it stays shown.

Native: `app/src/pictures`: spoilers; NSFW with guilds

Needs: `i18n/index.js`

Verify: `node e2e/nsfw.mjs`, `node e2e/spoilers.mjs`, `node e2e/video.mjs`; no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageEmbeds.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “{{label}}: {{name}}, select to reveal” | 14 | partial | by hand |

### `hooks/useSwipePanes.js`

**missing** · 443 lines · The phone layout's two panes, Discord style: the list (rail + conversations or channels) underneath, and the content (the chat) on top, which slides in from the right.

Needs: `utils/mobilePanes.js`, `utils/overlayHistory.js`, `utils/phoneHistory.js`, `hooks/usePointerDrag.js`

Verify: `npx vitest run src/hooks/useSwipePanes.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `popstate` on window |  | missing | unit |
| listens | `touchstart` on wrapper |  | missing | by hand |
| listens | `touchmove` on wrapper |  | missing | by hand |
| listens | `touchend` on wrapper |  | missing | by hand |
| listens | `touchcancel` on wrapper |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| useSwipePanes > shows the chat opened from a notification while the list was showing | missing | unit |
| useSwipePanes > shows the chat opened from a notification over another page, with the list behind it | missing | unit |
| useSwipePanes > still shows the list going to the chats from another page without opening one | missing | unit |
| useSwipePanes > goes back from a chat opened from another chat to its own list, as Discord does | missing | unit |
| useSwipePanes > does the same after the chat was swiped away | missing | unit |
| useSwipePanes > keeps other pages and threads as entries of their own | missing | unit |
| useSwipePanes > opens Settings on its list, and a page over it, Back going to the list | missing | unit |
| useSwipePanes > opens a Settings page loaded on its own, with the list behind it | missing | unit |
| useSwipePanes > closes a panel over the chat with Back, staying in the chat | missing | unit |
| useSwipePanes > takes the entry back out when the panel closes some other way | missing | unit |
| useSwipePanes > closes a panel when going to the list, landing on the list | missing | unit |
| useSwipePanes > does the same from a thread, whose entry was marked in place | missing | unit |
| useSwipePanes > goes to the list from a panel that closed a moment before (a tap outside it on the arrow) | missing | unit |
| useSwipePanes > puts a chat opened from a menu in the place of the chat under it | missing | unit |
| useSwipePanes > does the same from a menu over the list | missing | unit |
| useSwipePanes > goes past a closed menu's entry left under what it opened (a thread) | missing | unit |
| useSwipePanes swipe > leaves a touch on a slider alone, and slides back to the list from the chat | missing | unit |
| useSwipePanes swipe > leaves a touch on the corner player alone | missing | unit |
| springAt > starts where it was let go and comes to rest at the target | missing | unit |
| springAt > never turns back, however slow the frames | missing | unit |
| springFrames > lays the slide out from where it was let go to the target, never turning back | missing | unit |
| springFrames > starts a tap's slide moving at once, without overshooting | missing | unit |
| springFrames > keeps a flick past the edge on screen | missing | unit |
| movement before a touch is judged sideways or not | missing | line 39 |
| A slide no finger set going (a tap on the back arrow or a conversation, the back button) starts at this share of the speed that would bring it in on a plain decelerating curve:… | missing | line 45 |
| Touches that start in these don't move the panes (their own gestures, or panels over the chat; '[role="slider"]': our own sliders, such as a video's seek bar or a voice message's… | missing | line 51 |
| Where the spring has the panes 't' seconds after leaving 'from' at 'v' (px/s) for 'target', and how fast they're moving: the exact solution, not steps per frame. | missing | line 76 |
| The spring from 'from' (at 'v' px/s) to 'target', laid out as positions every FRAME\_S until it comes to rest there (the last one), held between 0 and 'w'. | missing | line 87 |
| The speed (px/s) a slide from 'from' to 'target' starts at when no finger set it going. | missing | line 100 |
| In a ref: react-router makes a new one each navigation, and the popstate listener mustn't be swapped while a popstate is being handled (the new one wouldn't hear it). | missing | line 127 |
| Shows the chosen pane at rest (the classes the CSS hides the other one by). | missing | line 177 |
| Picks the pane; it's shown when the panes next come to rest (now, if they aren't moving). | missing | line 203 |
| The chat shows this page now, even if the URL didn't change (swiped to from the list of a guild opened on the rail): going back must keep it, not restore the chat shown before. | missing | line 206 |
| Slides to 'next' from wherever the panes are (mid-drag, mid-slide or at rest), carrying the finger's speed 'v' (px/s; none: a tap's, TAP\_SPEED). | missing | line 212 |
| After the click that asked for it: a list row's link navigates (replacing its entry) after its onClick has run, and the mark goes on the entry it makes. | missing | line 224 |
| popstate lands here again, already on its way | missing | line 234 |
| Back and forward: an entry with the mark is the chat, one without is the list. | missing | line 302 |
| The page the chat shows. A back to the list's entry renders (react-router hears popstate first) before the panes know, so a pop counts only onto the chat's entry. | missing | line 323 |
| A navigation while the chat shows (a link in a message, an answered call) makes an entry without the mark: mark it in place. | missing | line 330 |
| Speed over the last ~100ms (px/ms); an older sample would dull a quick flick. | missing | line 355 |
| A second finger (scrolling, pinching) mid-swipe: the swipe ends there, never leaving the panes half way. | missing | line 369 |
| Where the content is when the finger lands (caught mid-slide, it stops there). | missing | line 376 |
| Panes that aren't at rest (sliding, or somehow left part way) are grabbed at once, so even a tap settles them. | missing | line 383 |
| The browser is scrolling already and won't be stopped: let the panes go. | missing | line 409 |

### `hooks/useSwipeToReply.js`

**missing** · 102 lines · Touches that start in these keep their own gestures (the inline editor, sliders, videos; our own sliders are '[role="slider"]', such as a video's seek bar or a voice message's waveform).

Needs: `hooks/usePointerDrag.js`, `hooks/useSwipePanes.js`

Verify: `npx vitest run src/hooks/useSwipeToReply.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `touchstart` on scroller |  | missing | by hand |
| listens | `touchmove` on scroller |  | missing | by hand |
| listens | `touchend` on scroller |  | missing | by hand |
| listens | `touchcancel` on scroller |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| useSwipeToReply > replies to a message swiped far enough left, and springs it back | missing | unit |
| useSwipeToReply > does nothing for a short swipe, a rightward one, scrolling or a refused row | missing | unit |
| useSwipeToReply > leaves the inline editor and sliders (a video's seek bar) alone, and is off when disabled | missing | unit |
| useSwipeToReply > follows the finger up to the reply point, then resists | missing | unit |
| movement before a touch is judged sideways or not (as the panes) | missing | line 5 |
| pulled at least this far left when let go: a reply | missing | line 6 |
| How far the message moves for a finger 'dx' px from where the swipe was decided (left only). | missing | line 12 |
| Phones: swiping a message to the left replies to it, like Discord. | missing | line 25 |

### `hooks/useDoubleTap.js`

**missing** · 70 lines · Two taps closer together than this (in time and space) on a touch screen are a double tap.

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| What keeps its own clicks, so double-clicking it never counts: links, buttons (reactions, spoilers, mentions, the hover menu), text boxes (the inline editor), pictures and videos… | missing | line 7 |
| Double-clicking (with a mouse) or double-tapping (on a touch screen) an element: returns '{ props, tap }', props to spread on it and 'tap(event)' for its onClick to call (the row… | missing | line 22 |

### `components/EmojiSuggestions.jsx`

**partial** · 48 lines · The ":shortcode" autocomplete list shown above the composer (like Discord's).

Needs: `i18n/index.js`, `emoji/customEmoji.js`, `emoji/emojiIndex.js`, `emoji/emojiUsage.js`

Native: `app/src/suggestions.rs`. `node native/compare/suggesting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, mouseenter | div `.emoji-suggestion` | 18 | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| mousedown (not click) so the textarea keeps focus. | partial | line 23 |

### `components/CodeBlock.jsx`

**partial** · 52 lines · A ''' code block in drawn markdown, with a button copying its code. The text is read from the page when clicked, so drawing thousands of these (markdown is cached) keeps no copy of it, and highlighting's spans don't matter. The button sits in the &lt;pre> because the &lt;code> is what scrolls sideways, so it stays in the corner. Icon only, so selecting the message's text doesn't pick it up.

Needs: `i18n/index.js`, `components/Icon.jsx`

Verify: `npx vitest run src/components/CodeBlock.test.jsx`; `node e2e/codecopy.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.code-block-copy` | 40 | done | codecopy.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| CodeBlock > copies the code as typed: highlighted, several lines, no newline added | done | unit |
| CodeBlock > copies only its own block | missing | unit |
| CodeBlock > keeps inline code without a button | missing | unit |
| CodeBlock > goes back to Copy after a moment | done | unit |
| CodeBlock > says so when the clipboard refuses | missing | unit |
| CodeBlock > doesn't count as a click on the message | missing | unit |
| a tap isn't a tap on the message row | missing | line 20 |

### `utils/editActions.js`

**done** · 162 lines · What the text box menu (PageMenus) does: where a right-click in a text box is ('textBoxAt'), and cut, copy, paste, select all and spelling corrections there.

Needs: `i18n/index.js`, `utils/desktop.js`, `utils/spellcheck.js`, `spellcheck/personalDictionary.js`, `spellcheck/checker.js`, `spellcheck/words.js`, `spellcheck/spellcheckPlugin.js`

Native: `app/src/message_box/right_click.rs`. `node native/compare/correcting.mjs`.

Verify: no test of its own; through `src/components/PageMenus.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A right-click at (x, y) on 'element', a text box: { box, view, start, end, hasSelection, readOnly, secret, word } ('word' { word, from, to } is the word clicked on, if any). | done | line 26 |
| The browser puts the caret where it was right-clicked (unless that was in the selection). | done | line 47 |
| As if typed: the field's own undo and its onChange both see it. | done | line 145 |
| Whether 'word' is misspelled and what could replace it: { suggestions } or null. | done | line 149 |

### `utils/imageActions.js`

**partial** · 142 lines · What can be done with a picture (ImageMenu: right-click it in a message or in the full-screen viewer, or hold it in the viewer on a phone).

Needs: `i18n/index.js`, `utils/desktop.js`, `utils/saveFile.js`, `utils/imageLink.js`, `utils/imageGallery.js`

Native: `native/app/src/picture_menu.rs`. `node native/compare/viewer.mjs`. `node native/compare/bots.mjs`: one with a link. A webhook's come with guilds.

Verify: `npx vitest run src/utils/imageActions.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Copy Image” |  | done | unit |
| menu item | “Save Image” |  | done | unit |
| menu item | “Copy Link” |  | done | unit |
| menu item | “Open Link” |  | done | unit |
| menu item | “Open Image” |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| picture menus > offers the link of a plain picture, but never an encrypted attachment's (its key) | done | unit |
| picture menus > offers no link for a picture on this device (an attachment being written) | done | unit |
| picture menus > opens an encrypted picture in a chat in the browser from the desktop app, by where it is, never its key | done | unit |
| picture menus > saves and opens the decrypted copy of an encrypted picture, and copies and opens a plain one's link | done | unit |
| picture menus > copies a PNG to the clipboard, and says so when the browser can't | done | unit |
| picture menus > finds the picture under a right-click: attachments, embed and file images, not emoji or icons | done | unit |
| The picture's displayable URL: the decrypted copy already in memory when there is one. | done | line 16 |
| Other sites' pictures are fetched like they're shown: without telling them where from. | done | line 28 |
| Copies the picture itself. The ClipboardItem gets a promise, so the clipboard write starts within the click (Safari needs that) while the picture is fetched or decrypted. | done | line 44 |
| A site that doesn't let other pages read its pictures (no CORS) can't be copied. | done | line 54 |
| The picture a right-click at 'target' is on, as a gallery item, or null: a message's image attachment or GIF (registered with the gallery), or a webhook's embed or file image. | partial | line 119 |

### `utils/pageMenuTarget.js`

**partial** · 39 lines · What a right-click on 'element' gets from PageMenus, given the page's selected text: { kind: 'image', item } \| { kind: 'text' } \| { kind: 'page', link, selected, userId, webhook } \| null.

Needs: `utils/imageGallery.js`, `utils/editActions.js`, `utils/imageActions.js`

Native: a picture (`native/app/src/pictures`) and a text box; links, selected text and people not yet.

Verify: no test of its own; through `src/components/MessageList.test.jsx`, `src/components/PageMenus.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Not a link worth offering. | missing | line 21 |

### `components/SidebarWrapper.jsx`

**done** · 13 lines · The left side: the sidebars in a row, with 'footer' (the user panel) across the bottom, and 'resizer' (SidebarResizer) on its right edge.

Verify: `node e2e/sidebarfade.mjs`, `node e2e/bots.mjs`, `node e2e/themeparts.mjs`, `node e2e/titlebar.mjs`; no test of its own; through `src/components/Layout.test.jsx`

### `components/SidebarResizer.jsx`

**done** · 73 lines · The right edge of the column beside the rail (computer only): drag it to make the DM list, channel list and Settings' column wider or narrower, all at once.

Needs: `i18n/index.js`, `utils/sidebarWidth.js`

Verify: `node e2e/sidebar.mjs`, `node e2e/streamcorner.mjs`; no test of its own; through `src/components/Layout.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, pointermove, pointerup, pointercancel, lostpointercapture, doubleclick, keydown | div “Resize sidebar” | 25 | done | by hand |
| key | `ArrowLeft` |  | done | by hand |
| key | `ArrowRight` |  | done | by hand |
| key | `Home` |  | done | by hand |
| key | `End` |  | done | by hand |

### `components/StatusEmojiButton.jsx`

**done** · 57 lines · The custom status's emoji: a button showing it (a smiley without one) that opens the emoji picker by it, and ✕ to remove it (unless 'removable' is false).

Needs: `i18n/index.js`, `components/Icon.jsx`, `components/EmojiPicker.jsx`, `components/MessageReactions.jsx`, `utils/reactionPickerPosition.js`

Verify: `node e2e/statusemoji.mjs`, `node e2e/doubleclick.mjs`; no test of its own; through `src/components/UserProfile.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button “Change the emoji / Add an emoji” | 31 | done | by hand |
| click | button “Remove the emoji” | 45 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| the button's rect while the picker is open | done | line 14 |
| Don't let the open picker's outside-click handler close it before this toggles. | done | line 38 |

### `services/profileService.js`

**missing** · 52 lines · Must match MAX\_AVATAR\_UPLOAD\_BYTES in server/avatarImage.js (pictures and banners).

Needs: `i18n/index.js`, `utils/api.js`

Verify: no test of its own; through `src/components/UserProfile.test.jsx`, `src/components/group/GroupMembers.test.jsx`; on screen through `node e2e/copyids.mjs`, `node e2e/statusemoji.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Why a picked picture or banner can't be used (shown as is), or null. | missing | line 7 |
| Someone's profile's tabs (server/routes/userProfiles.js): { memberSince, activity, mutualFriends, mutualGuilds, hidden? }, each null when they hide it. | missing | line 35 |

### `utils/imageZoom.js`

**done** · 65 lines · Geometry for the image viewer. A view is { scale, x, y }: the image is drawn at its natural size times 'scale', with its centre offset by (x, y) px from the stage's centre.

Native: `native/client/src/zoom.rs`, with the same tests.

Verify: `npx vitest run src/utils/imageZoom.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| imageZoom > fits large images inside the stage and leaves small ones at their size | done | unit |
| imageZoom > keeps the scale between fit and the maximum | done | unit |
| imageZoom > centres an axis the image does not fill and stops panning past the edges | done | unit |
| imageZoom > keeps the point under the cursor still when zooming | done | unit |
| imageZoom > double click zooms to actual size, or double the size for small images, and back | done | unit |
| Largest zoom, relative to the image's natural size (or to the fitted size, if larger). | done | line 5 |

### `hooks/useCornerDrag.js`

**done** · 94 lines · The corner players (Layout's .corner-players: a watched stream, a message's video, Watch Together's mini player) are dragged as one, from anywhere on them but their controls, and snap to the nearest of the screen's four corners when let go, like Discord's picture in picture.

Needs: `utils/swallowNextClick.js`

Native: `app/src/corner_slot.rs`

Verify: `npx vitest run src/hooks/useCornerDrag.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `pointermove` on box |  | done | `compare/corner.mjs` |
| listens | `pointerup` on box |  | done | `compare/corner.mjs` |
| listens | `pointercancel` on box |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| cornerFor > picks the corner nearest the middle of the box | done | unit |
| dragging the corner players > follows the pointer, snaps to the nearest corner and keeps it | done | `compare/corner.mjs` |
| dragging the corner players > leaves clicks alone: a small move, or on a button | done | `compare/corner.mjs` |
| Under this, it's a click, not a drag. | done | `compare/corner.mjs` |
| What's dragged: the small players, not a docked or full-screen one, nor their controls. | done | `compare/corner.mjs` |
| Not text selection or the video's own dragging. | n/a (browser) | line 53 |

### `hooks/useSheetDismiss.js`

**missing** · 100 lines · The scrollable element (between 'el' and 'stop') a touch on 'el' would scroll, if any.

Verify: no test of its own; through `src/components/UserProfile.test.jsx`; on screen through `node e2e/userprofile.mjs`, `node e2e/statusemoji.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `touchstart` on sheet |  | missing | by hand |
| listens | `touchmove` on sheet |  | missing | by hand |
| listens | `touchend` on sheet |  | missing | by hand |
| listens | `touchcancel` on sheet |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A full-screen sheet on a phone (the full profile, UserProfile) that a downward swipe closes: anywhere on it while what's under the finger is scrolled to the top. | missing | line 17 |

### `components/UserProfile.jsx`

**missing** · 525 lines · What the colour picker starts at before a colour is chosen (the app's accent).

Uses, from later phases: `voice/soundboard.js` (9). Leave those parts out until then.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/presence.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `components/guild/GuildIcon.jsx`, `components/Avatar.jsx`, `utils/permissions.js`, `components/ImageCropper.jsx`, `components/ProfileBanner.jsx` and 8 more

Verify: `npx vitest run src/components/UserProfile.test.jsx`; `node e2e/userprofile.mjs`, `node e2e/statusemoji.mjs`, `node e2e/avatarcrop.mjs`, `node e2e/groupcard.mjs` (and 7 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown | div `.vc-dialog-backdrop` | 105 | missing | by hand |
| click | button “Close” | 114 | missing | unit |
| click | button “Close” | 115 | missing | unit |
| click | button “View profile picture” | 122 | missing | unit |
| click | button “Message” | 227 | missing | unit, userprofile.mjs |
| click | button `.user-profile-tab` | 142 | missing | userprofile.mjs |
| click | button `.user-profile-row` | 170 | missing | userprofile.mjs |
| click | button `.user-profile-row` | 187 | missing | userprofile.mjs |
| change | file | 264 | missing | by hand |
| click | button “Change banner image” | 286 | missing | unit |
| change | color “Banner colour” | 290 | missing | unit |
| click | button “Remove banner” | 293 | missing | by hand |
| click | button “Change profile picture” | 310 | missing | unit |
| click | button “Remove profile picture” | 314 | missing | by hand |
| change | select `.form-select` | 463 | missing | by hand |
| click | button “Preview {{name}}” | 481 | missing | by hand |
| key | `Escape` |  | missing | unit |
| key | `Enter` |  | missing | unit |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| UserProfile > shows someone's banner, bio and tabs; the picture opens in the image viewer | missing | unit |
| UserProfile > Message opens the conversation and closes the profile; an error keeps it open | missing | unit |
| UserProfile > has no Message on your own profile or a deleted account's | missing | unit |
| UserProfile > leaves out the tabs they hide | missing | unit |
| UserProfile > lets you edit your own in place, and says when your activity is off | missing | unit |
| UserProfile > picks your join sound from any of your guilds' sounds, only on your own | missing | unit |
| UserProfile > doesn't show someone else's join sound | missing | unit |
| Someone's full profile (Discord's), over everything: a bigger banner and picture (the picture opens in the image viewer, to see it whole or save it), names, status, custom status,… | missing | line 40 |
| Shorter on a phone, so all four fit. | missing | line 99 |
| Beside the picture, not in it: everything in a .status-avatar but its icon is masked. | missing | line 128 |
| The Activity tab: what they're playing now (as on their card), then each game of the last 30 days with its time in all and when it was last played. | missing | line 206 |
| while picking, before it's saved | missing | line 272 |
| The colour input fires as it's dragged: saved once it rests. | missing | line 275 |
| A text of your profile that's edited where it's shown (no pencil, no Save): it looks like the text until clicked; Enter (or Ctrl+Enter when 'multiline', where Enter is a new line)… | missing | line 325 |
| Follows the saved text (here or from another device) unless it's being edited. | missing | line 334 |
| Your custom status, as the user menu has it: the emoji button (a pick saves at once) and the text, edited where it's shown. | missing | line 409 |
| Your join sound, played for everyone in a guild's voice channel when you join it, the same in every guild: any sound of any guild you're in (grouped by guild), or none. | missing | line 452 |

### `components/UserProfileHost.jsx`

**missing** · 14 lines · Draws the full profile opened from anywhere (utils/userProfile.js openUserProfile), one at a time: opening another (a mutual friend) replaces it.

Needs: `utils/userProfile.js`, `components/UserProfile.jsx`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useFaviconDot.js`

**missing** · 16 lines · The red dot on the browser tab's icon (from Layout): unread DMs and group messages, and guild mentions, as in Discord.

Needs: `utils/desktop.js`, `utils/faviconDot.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/usePageTitle.js`

**done** · 94 lines · The browser tab's title, and the desktop app's window title (Electron's window follows the page's &lt;title>).

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/desktop.js`, `utils/groupDisplay.js`

Native: `app/src/pages.rs` (`Pages::title`), `app/src/title_bar.rs`. `node native/compare/guilds.mjs`.

Verify: `npx vitest run src/hooks/usePageTitle.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| page titles > web: Discord-style, with who and where | n/a (browser) | unit |
| page titles > web: what is not known yet is left out | n/a (browser) | unit |
| page titles > desktop: only the area, never who a chat is with | done | unit |
| An in-app page's title (Layout's routes): { desktop, web, guild }. | done | line 14 |
| What the desktop app's title bar shows (components/DesktopTitleBar.jsx): { text, guild }, the window's title and the guild it's in, if any. | done | line 55 |
| Layout's: the title of whichever page is open. | done | line 89 |

### `components/ConnectionStrip.jsx`

**done** · 66 lines · How long trouble lasts before the strip shows: a phone back from the background reconnects in a moment, and needn't flash it.

Native: `app/src/connection.rs`. `node native/compare/pieces.mjs`.

Needs: `i18n/index.js`, `utils/offlineMode.js`, `utils/connection.js`, `utils/api.js`, `utils/ws-client.js`

Verify: `node e2e/errors.mjs`; no test of its own; through `src/components/Layout.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Try now” | 62 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The connection strip (utils/connection.js): Voicaw can't be reached while the app is in use. | done | line 13 |
| Only requests went unanswered (the socket may be fine): ask now and then whether Voicaw answers again; any answer clears it. | done | line 38 |

### `components/PaneBackButton.jsx`

**missing** · 20 lines · Phones: the arrow at the start of a chat's header, Discord style.

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `components/Icon.jsx`

Verify: `node e2e/android.mjs`, `node e2e/back.mjs`, `node e2e/botdms.mjs`, `node e2e/composerback.mjs` (and 12 more scripts that touch it); no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back” | 15 | missing | android.mjs |

### `components/FileDropOverlay.jsx`

**partial** · 23 lines · Over the whole window while files are dragged in (see useWindowFileDrop): dropping them anywhere attaches them to the message being written.

Native: `drop_here` in `native/app/src/composer_files.rs`. `node native/compare/tray.mjs`.

Needs: `i18n/index.js`, `components/Icon.jsx`

Verify: `node e2e/filedrop.mjs`; no test of its own; through `src/components/Composer.test.jsx`

### `hooks/useFileDrop.js`

**partial** · 74 lines · Only drags carrying files (so dragging text still works).

Native: `ChatPane` (`native/app/src/chat_pane.rs`): the toolkit tells when files are over the window, and when they left it. `node native/compare/tray.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `dragstart` on window |  | missing | by hand |
| listens | `dragend` on window |  | missing | by hand |
| listens | `dragenter` on window |  | partial | by hand |
| listens | `dragleave` on window |  | partial | by hand |
| listens | `dragover` on window |  | partial | by hand |
| listens | `drop` on window |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Files dropped anywhere on the window, like Discord: while 'enabled', a file dragged in from outside the app makes 'dragging' true (the caller shows an overlay) and dropping it… | partial | line 6 |
| dragenter/dragleave fire for every element crossed; the count is 0 once the drag has left the window. | partial | line 18 |

### `hooks/useImageLink.js`

**missing** · 32 lines · A link to a picture in a chat (utils/imageLink.js, the desktop app's Open Image): once chat 'chatId' has loaded ('ready'), if the link is for it and for this account ('userId'; another account's link waits for ImageLinkAccount), takes the link out of the address, scrolls to the message ('jumpToMessage', ChatPane's) and opens the picture in the viewer with the message's others.

Needs: `contexts.js`, `utils/imageLink.js`, `utils/imageGallery.js`

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `hooks/useLocationJump.js`

**missing** · 20 lines · A chat opened with 'state.jumpToMessage: { chatId, messageId }' (the corner video's Go to message, components/FloatingVideo.jsx) scrolls to that message once it has loaded (older history too, by 'jumpToMessage').

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `components/ReportDialog.jsx`

**partial** · 109 lines · Reporting a message or a person to Voicaw's admins (server/reports.js).

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `utils/blocks.js`, `services/reportService.js`

Native: `app/src/report_dialog.rs`. `node native/compare/menu.mjs`. Guilds' and webhooks' messages: `node native/compare/channel.mjs`.

Verify: `npx vitest run src/components/ReportDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Done” | 57 | done | by hand |
| click | button “Cancel” | 69 | done | by hand |
| submit | form | 74 | done | by hand |
| change | radio | 80 | done | by hand |
| change | textarea `.form-control` | 87 | done | by hand |
| change | checkbox | 92 | done | by hand |
| change | checkbox | 100 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| reporting > never sends an encrypted message's text unless the reporter ticks to share it | done | unit |
| reporting > shares the text when ticked, and can block them too | done | unit |
| reporting > has nothing to share for a guild message (the server has it) | missing | unit |
| reporting > a webhook's message: Also block blocks the webhook | done | unit |
| reporting > reports a person | done | unit |
| a blocked person’s message > stays collapsed until shown | missing | unit |

### `hooks/useFloatingCard.js`

**done** · 59 lines · A person's card opened from a side list (the guild member list, a group DM's members): it floats over the chat, left of the list at the row's height; without room there (phones, where the list fills the screen) centred below the row.

Native: `place` and `Opened` in `app/src/card/mod.rs`. `node native/compare/card.mjs`.

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`, `src/components/guild/MemberList.test.jsx`; on screen through `node e2e/groupcard.mjs`, `node e2e/grouppictures.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |
| listens | `resize` on window |  | done | by hand |

### `hooks/useSwipeToClose.js`

**missing** · 96 lines · A full-screen panel on a phone (the guild member list) that a swipe to the right drags away and closes, like the chat sliding back to the list (useSwipePanes, which leaves touches on the panel alone).

Needs: `hooks/useSwipePanes.js`

Verify: `npx vitest run src/hooks/useSwipeToClose.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `touchstart` on el |  | missing | by hand |
| listens | `touchmove` on el |  | missing | by hand |
| listens | `touchend` on el |  | missing | by hand |
| listens | `touchcancel` on el |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| useSwipeToClose > follows a swipe to the right and closes when it goes far enough | missing | unit |
| useSwipeToClose > settles back for a short swipe, a leftward one or scrolling | missing | unit |
| useSwipeToClose > does nothing when off | missing | unit |
| movement before a touch is judged sideways or not | missing | line 4 |

### `hooks/useDragReorder.js`

**missing** · 64 lines · Reordering a vertical list by dragging (the guild rail), on usePointerDrag.

Needs: `hooks/usePointerDrag.js`

Verify: no test of its own; through `src/components/voice/WatchPartyPanel.test.jsx`; on screen through `node e2e/watchparty.mjs`, `node e2e/watchsearch.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Where the dragged item would go: before the first other item whose middle is below it. | missing | line 17 |
| A touch held down: the long press (or drag) handles it, not the browser's link menu. | missing | line 55 |

### `components/ImageMenu.jsx`

**done** · 25 lines · A picture's menu (utils/imageActions.js): Copy Image, Save Image, and Copy / Open Link (or Open Image for an encrypted attachment).

Needs: `hooks/useAuth.js`, `i18n/index.js`, `components/ContextMenu.jsx`, `utils/imageActions.js`

Native: `native/app/src/picture_menu.rs`. `node native/compare/viewer.mjs`.

Verify: no test of its own; through `src/components/ImageViewer.test.jsx`, `src/components/PageMenus.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/draftviewer.mjs`

### `hooks/useImageHold.js`

**missing** · 37 lines · On a phone, holding a picture inside an element (a document, its cover, the document editor) opens its menu (ImageMenu, as a sheet), as right-clicking does on a computer (PageMenus).

Needs: `contexts.js`, `hooks/useLongPress.js`, `utils/imageGallery.js`, `utils/imageActions.js`

Verify: no test of its own; through `src/components/documents/DocChannelView.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/docslive.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Only a touch on a picture counts; elsewhere the page scrolls and selects as usual. | missing | line 26 |

### `components/UpdateBanner.jsx`

**missing** · 54 lines · A small floating notice when a new version of Voicaw is ready.

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/formatBytes.js`, `utils/appUpdate.js`

Verify: `npx vitest run src/components/UpdateBanner.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Updating… / Update” | 43 | missing | unit |
| click | button “Dismiss” | 47 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| UpdateBanner > appears when an update is ready and applies it | missing | unit |
| UpdateBanner > can be dismissed until the next update | missing | unit |
| AppUpdateSettings > checks for updates on request | missing | unit |
| AppUpdateSettings > offers to update once one is ready | missing | unit |
| the Android app updating itself > offers a newer version, downloads it on Update, then waits for Android | missing | unit |
| the Android app updating itself > offers it again when Android was told no, and says when the download failed | missing | unit |
| the Android app updating itself > shows the installed version, and that Google Play updates its build | missing | unit |
| the Android app updating itself > doesn't offer anything when it's up to date | missing | unit |

### `hooks/useDesktopDownloads.js`

**done** · 75 lines · How long the download popup stays after the last file finished, unless the pointer or focus is on it.

Needs: `utils/desktop.js`

Native: `native/app/src/saved.rs`

Verify: no test of its own; through `src/components/DownloadsPopup.test.jsx`; on screen through `node e2e/downloads.mjs`, `node e2e/desktopdownloads.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The desktop app's finished downloads (electron/downloads.js), newest first, for the popup: [{ id, name, folder, error }]. | done | line 10 |

### `components/DownloadsPopup.jsx`

**done** · 59 lines · The desktop app's "Download complete" popup in the top corner, as a browser shows one: each file just saved with Open file, Show in folder and Delete.

Needs: `i18n/index.js`, `components/Icon.jsx`, `hooks/useDesktopDownloads.js`

Native: `native/app/src/saved.rs`, checked by `node native/compare/saved.mjs`; opening and the bin are `native/desktop/src/files.rs`

Verify: `npx vitest run src/components/DownloadsPopup.test.jsx`; `node e2e/downloads.mjs`, `node e2e/desktopdownloads.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerenter, pointerleave, focus, blur | div “Downloads” | 16 | done | unit |
| click | button “Close” | 28 | done | unit |
| click | button “Open file” | 44 | done | unit |
| click | button “Show in folder” | 47 | done | unit |
| click | button “Delete” | 50 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| DownloadsPopup > shows each finished file, newest first, and goes by itself | done | unit |
| DownloadsPopup > stays while the pointer is on it | done | unit |
| DownloadsPopup > opens, shows and deletes the file by its id | done | unit |
| DownloadsPopup > says when the file can't be opened or is gone | done | unit |
| DownloadsPopup > closes with × | done | unit |

### `components/OfflineBanner.jsx`

**missing** · 36 lines · Offline mode (utils/offlineMode.js): says the app is showing this device's offline copy, read-only; once the server answers again, Reconnect reloads the app online.

Needs: `i18n/index.js`, `utils/offlineMode.js`, `components/Icon.jsx`

Verify: `node e2e/logoutoffline.mjs`, `node e2e/offline.mjs`, `node e2e/offlinepwa.mjs`; no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Reconnect” | 26 | missing | offline.mjs |
| click | button “Dismiss” | 30 | missing | by hand |

### `components/Toasts.jsx`

**done** · 37 lines · The toasts services/toasts.js holds, stacked above the message box.

Native: `app/src/toast.rs`. `node native/compare/pieces.mjs`.

Needs: `i18n/index.js`, `components/Icon.jsx`, `services/toasts.js`

Verify: `node e2e/errors.mjs`; no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Try again” | 21 | done | errors.mjs |
| click | button “Close” | 29 | done | by hand |

### `hooks/useImageSrc.js`

**done** · 23 lines · A gallery item's displayable URL: { src, error }.

Needs: `utils/imageGallery.js`

Native: `native/app/src/viewer/stage.rs`.

Verify: no test of its own; through `src/components/ImageViewer.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/draftviewer.mjs`

### `components/PageMenus.jsx`

**partial** · 132 lines · Our menus in place of the browser's, wherever a right-click has nothing of its own (channels, messages... handle theirs first): a picture (ImageMenu), a text box (spelling corrections, Add to Dictionary, Cut / Copy / Paste / Select All, and Spellcheck on or off), a link to another site (Copy Link, Open Link), selected text (Copy), a person (anything marked 'data-user-id': the person's menu, utils/personMenu.js) and…

Needs: `hooks/useAuth.js`, `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/saveFile.js`, `utils/copyId.js`, `components/ContextMenu.jsx`, `utils/safetyDialogs.js`, `utils/personMenu.js`, `utils/spellcheck.js`, `spellcheck/personalDictionary.js`, `utils/editActions.js` and 2 more

Native: only a text box's: `app/src/message_box/right_click.rs`. `node native/compare/correcting.mjs`.

Verify: `npx vitest run src/components/PageMenus.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Add to Dictionary” |  | done | unit |
| menu item | “Cut” |  | done | unit |
| menu item | “Copy” |  | missing | unit |
| menu item | “Paste” |  | done | unit |
| menu item | “Select All” |  | done | unit |
| menu item | “Spellcheck” |  | done | unit |
| menu item | “Copy Link” |  | missing | unit |
| menu item | “Open Link” |  | missing | unit |
| listens | `contextmenu` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| our right-click menus > in a text box: spelling fixes for the word clicked, then the usual edit items | done | unit |
| our right-click menus > turns spellcheck off and on from the menu | done | unit |
| our right-click menus > offers Cut and Copy only with something selected, and neither in a password | done | unit |
| our right-click menus > on another site's link: Copy Link and Open Link | missing | unit |
| our right-click menus > leaves Shift+right-click, and phones, to the browser | missing | unit |
| our right-click menus > on a person (a message's author, a mention...): Copy User ID | done | unit |
| our right-click menus > on someone else: Block (asking first) and Report, then Copy User ID; none of those on yourself | missing | unit |
| our right-click menus > on a webhook's name: Block Webhook (asking first) and Copy Webhook ID | done | unit |
| How long the menu waits for spelling suggestions before opening without them. | done | line 33 |
| A person held on a phone: their menu as a sheet. | missing | line 91 |

### `components/SafetyDialogs.jsx`

**partial** · 99 lines · What a right-click menu's item opened when it asks first (utils/safetyDialogs.js): Block, Report, and a person's menu's Remove Friend, Make Owner, Kick and Ban, and for global admins Make Admin, Remove Admin and Suspend Account (with a reason) (utils/personMenu.js).

Needs: `i18n/index.js`, `services/guildService.js`, `components/guild/ConfirmDialog.jsx`, `utils/blocks.js`, `utils/safetyDialogs.js`, `utils/friends.js`, `utils/adminUsers.js`, `components/ReportDialog.jsx`

Native: `app/src/safety.rs`: blocking and reporting; `app/src/person_menu.rs`: friends and guilds. `node native/compare/menu.mjs`, `node native/compare/members.mjs`. Admins' come with E5.

Verify: `node e2e/moderation.mjs`; no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | textarea `.form-control` | 39 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| As Settings → Admin → Reports' Suspend, without a report. | missing | line 26 |

### `components/ImageLinkAccount.jsx`

**missing** · 33 lines · A link to a picture (utils/imageLink.js, the desktop app's Open Image) from another account than the one logged in here: says so, and offers to log out, keeping the link, so logging in as that account opens the picture.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/guild/Modal.jsx`, `utils/imageLink.js`

Verify: no test of its own; through `src/App.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 24 | missing | by hand |
| click | button “Log out” | 25 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| the other account's name, once the profiles have loaded | missing | line 14 |

### `hooks/useInbox.js`

**missing** · 46 lines · The desktop app's inbox (components/Inbox.jsx): what notified you lately (GET /inbox, server/inbox.js), each entry worded as its notification was, DM and group previews decrypted here.

Needs: `utils/api.js`, `services/pushNotifications.js`

Verify: no test of its own; through `src/components/DesktopTitleBar.test.jsx`; on screen through `node e2e/titlebar.mjs`, `node e2e/themeparts.mjs`

### `components/Inbox.jsx`

**missing** · 85 lines · The desktop app's title bar's Inbox: what notified you over the last 30 days (useInbox), newest first, unread ones marked; clicking one opens its chat as its notification would.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `hooks/useInbox.js`

Verify: `node e2e/titlebar.mjs`, `node e2e/themeparts.mjs`; no test of its own; through `src/components/DesktopTitleBar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.inbox-entry` | 39 | missing | titlebar.mjs |
| click | button “Inbox” | 66 | missing | titlebar.mjs |
| key | `Escape` |  | missing | by hand |
| listens | `pointerdown` on document |  | missing | by hand |
| listens | `keydown` on document |  | missing | by hand |

### `hooks/useDesktopWindow.js`

**done** · 36 lines · The desktop app's window, for its title bar (components/DesktopTitleBar.jsx): { maximized, fullScreen, focused }, kept up to date.

Needs: `utils/desktop.js`

Verify: no test of its own; through `src/components/DesktopTitleBar.test.jsx`; on screen through `node e2e/titlebar.mjs`, `node e2e/android.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `currententrychange` on nav |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Whether the history has somewhere to go back or forward to (the title bar's arrows). | done | line 21 |

### `components/DesktopTitleBar.jsx`

**partial** · 73 lines · The desktop app's title bar (the window has none of its own: electron/main.js), on every page: back and forward (the browser's, as the mouse's side buttons), the page's title with its guild's icon, the inbox once logged in and, but on macOS (whose own buttons sit at its left), minimise, maximise and close.

Needs: `i18n/index.js`, `utils/desktop.js`, `components/Icon.jsx`, `components/guild/GuildIcon.jsx`, `hooks/usePageTitle.js`, `components/Inbox.jsx`, `hooks/useDesktopWindow.js`

Native: `app/src/title_bar.rs`. `node native/compare/guilds.mjs`, `compare/window.mjs`. The inbox comes with notifications (E6).

Verify: `npx vitest run src/components/DesktopTitleBar.test.jsx`; `node e2e/titlebar.mjs`, `node e2e/android.mjs`, `node e2e/downloads.mjs`, `node e2e/imagemenu.mjs` (and 4 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back” | 35 | done | titlebar.mjs |
| click | button “Forward” | 39 | done | titlebar.mjs |
| click | button “Minimise” | 52 | done | unit |
| click | button `.title-bar-window-button` | 56 | done | by hand |
| click | button “Close” | 63 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| DesktopTitleBar > shows the page's title, with its guild's icon in a guild, and leaves room for itself | done | unit |
| DesktopTitleBar > works the window: minimise, maximise (restore once maximised), close | done | unit |
| DesktopTitleBar > has no inbox before logging in | missing | unit |
| DesktopTitleBar > the inbox lists what notified you, worded as notifications, and opens one | missing | unit |
| DesktopTitleBar > says so when the inbox is empty | missing | unit |

## Phase 6: Signing up, logging in, gates

What stands between opening the app and using it. Needs phases 1, 2, 3, 5.

### `components/RecoveryCodeDisplay.jsx`

**partial** · 83 lines · Shows a new recovery code once, with copy / save buttons, and only lets the user go on once they say they've kept it.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/saveFile.js`

Verify: `node e2e/twofactor.mjs`, `node e2e/recovery.mjs`; no test of its own; through `src/components/AccountSecuritySettings.test.jsx`, `src/components/Login.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Copied / Copy” | 56 | partial | by hand |
| click | button “Save as file” | 57 | partial | by hand |
| change | checkbox | 63 | done | by hand |
| click | button “Please wait…” | 66 | done | by hand |
| click | button “Skip for now” | 75 | done | by hand |

### `services/logout.js`

**missing** · 112 lines · How long logging out waits for the server (turning off this device's notifications, hanging up, ending the session) before going on without it: a server that's down or doesn't answer mustn't keep anyone logged in on this device.

Uses, from later phases: `voice/voiceClient.js` (9), `voice/callClient.js` (9), `services/shareService.js` (8). Leave those parts out until then.

Needs: `utils/android.js`, `utils/loginToken.js`, `services/offlineCopy.js`, `utils/api.js`, `services/pushSecret.js`, `services/pushService.js`, `utils/ws-client.js`, `services/keyStore.js`, `services/groupCache.js`, `services/draftStore.js`, `services/unsentStore.js`, `services/forwardStore.js` and 1 more

Verify: `npx vitest run src/services/logout.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| logOut > ends the session on the server, then forgets the login | missing | unit |
| logOut > forgets the login when the server refuses connections | missing | unit |
| logOut > doesn't wait more than LOGOUT\_SERVER\_MS for a server that doesn't answer | missing | unit |
| logOut twice > runs once when asked again meanwhile | missing | unit |
| logOut twice > leaves a new login alone | missing | unit |
| forgetLogin > asks the server nothing | missing | unit |
| forgetLogin > tells the Android app to drop pushes from now on | missing | unit |
| forgetLogin > forgets everything stored for the account, but keeps this device's settings | missing | unit |
| forgetLogin > clears the rest when one part fails | missing | unit |
| The server's part of logging out, each step allowed to fail. | missing | line 31 |
| Before the token goes: the server must forget this device, or it would keep receiving this account's notifications after logout. | missing | line 35 |
| The token stops working on the server too (it may already have: logged out elsewhere). | missing | line 48 |
| localStorage keys that are about the account rather than this device: which channel each guild was last on, the chat the app reopens on and the DM page, collapsed categories and… | missing | line 56 |
| All of sessionStorage but the login page's suspension notice (set just before this runs). | missing | line 66 |
| Everything this device keeps for the logged-in account, forgotten without asking the server: the login, keys, group keys, the search and offline copies, drafts and the account's… | missing | line 74 |
| The Android app drops pushes from now on: a logout that couldn't reach the server leaves the phone's token registered to this account (utils/android.js setAndroidLoggedOut). | missing | line 83 |
| One logout at a time: ending the session also tells this device's own socket ('session\_revoked', which logs out too), and a second logout running late, after logging in again,… | missing | line 98 |

### `components/ServerChoice.jsx`

**partial** · 90 lines · Which server the login screen logs in to, and changing it (utils/server.js): the address is checked, then this device's login data is forgotten and the page reloads onto the new server.

Needs: `i18n/index.js`, `utils/server.js`, `services/logout.js`

Verify: `npx vitest run src/components/ServerChoice.test.jsx`; `node e2e/servers.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Change” | 50 | done | unit |
| submit | form `.login-server-form` | 58 | done | servers.mjs |
| change | input “Server address” | 61 | done | unit |
| click | button “Use {{host}}” | 79 | partial | by hand |
| click | button “Cancel” | 83 | done | servers.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| ServerChoice > shows the server the login screen logs in to | done | unit |
| ServerChoice > checks the address, forgets this device's login and reloads onto the new server | done | unit |
| ServerChoice > stays put when there is no Voicaw server there | partial | unit |
| Nothing from another server's account may stay (ids are only unique on one server). | done | line 20 |

### `components/Login.jsx`

**partial** · 404 lines · This account was just suspended while the app was open (ws-client): what to say, once.

Needs: `contexts.js`, `i18n/index.js`, `utils/errors.js`, `utils/ws-client.js`, `services/authService.js`, `components/RecoveryCodeDisplay.jsx`, `components/ServerChoice.jsx`

Verify: `npx vitest run src/components/Login.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| submit | form `.mb-3` | 209 | done | by hand |
| change | input “Code or backup code” | 210 | done | unit |
| click | button “Back to login” | 226 | done | unit |
| submit | form `.mb-3` | 245 | done | by hand |
| change | input “Username” | 246 | done | unit |
| change | input “Recovery code (XXXXX-XXXXX-…)” | 255 | done | by hand |
| change | password “New password” | 266 | done | by hand |
| change | password “New password again” | 276 | done | by hand |
| click | button “Back to login” | 290 | done | unit |
| submit | form `.mb-3` | 306 | done | by hand |
| change | input “Username” | 307 | done | unit |
| change | password “Password” | 315 | done | by hand |
| click | button “Forgot password?” | 327 | done | unit |
| submit | form | 334 | done | by hand |
| change | input “New Username” | 335 | done | by hand |
| change | password “New Password” | 344 | done | by hand |
| change | input “Invite code or link / Invite code or link (optional)” | 358 | done | by hand |
| change | textarea “Tell us why you want to join Voicaw” | 375 | done | unit |
| change | checkbox | 389 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Login - login form > shows a validation error when submitted without username/password | done | unit |
| Login - login form > opens the key backup with the OPAQUE exportKey, stores the keys, and logs in | done | unit |
| Login - login form > a login answered with the cookie keeps only what it says, no token | n/a (browser) | unit |
| Login - login form > refuses to log in if the server publishes different public keys than the backup holds | partial | unit |
| Login - login form > does not log in if the key backup cannot be opened | partial | unit |
| Login - login form > shows the same error for a wrong password and an unknown username | done | unit |
| Login - login form > shows the server's reason when it refuses, e.g. too many attempts | partial | unit |
| Login - two-factor > asks for a code, then opens the key backup with the same login | done | unit |
| Login - two-factor > goes back to the password when the ticket has expired | partial | unit |
| Login - account without a recovery code > shows a new code first and stores it only once the user continues | done | unit |
| Login - account without a recovery code > can skip if storing the code fails, and is asked again next time | done | unit |
| Login - register form > has no invite field while sign-ups are open | done | unit |
| Login - register form > needs an invite when sign-ups are invite only, and sends the code from a pasted link | done | unit |
| Login - register form > fills in the code from an invite link, optional when sign-ups need approval | partial | unit |
| Login - register form > asks why they want to join only while sign-ups need approval, and sends it | done | unit |
| Login - register form > needs a reason when admins say so, unless an invite skips the wait | done | unit |
| Login - register form > says when the server wants a reason | partial | unit |
| Login - register form > says when an invite doesn't work | done | unit |
| Login - register form > enters the app as waiting for approval | done | unit |
| Login - register form > explains the username rule before registering a name the server would refuse | done | unit |
| Login - register form > generates keys, backs them up with the OPAQUE exportKey, and registers | done | unit |
| Login - register form > requires a password of at least 10 characters | done | unit |
| Login - register form > alerts the user to log in manually when registration succeeds without a token | partial | unit |
| Login - register form > shows the server error message when initiateregister fails | partial | unit |
| Login - forgot password > resets the password with the recovery code, re-encrypting the keys on the device and replacing the code | done | unit |
| Login - forgot password > asks for a two-factor code last, after the new code is kept | done | unit |
| Login - forgot password > keeps the same new code when the two-factor code is refused | partial | unit |
| Login - forgot password > shows the server refusing a wrong code | partial | unit |
| Login - forgot password > checks the code format and that the passwords match before asking the server | partial | unit |
| Login - forgot password > goes back to the login form | done | unit |
| The terms of use a server's config doesn't name others (server/index.js 'termsUrl'). | done | line 28 |
| What a new username may be, after lower-casing (the server's rule: server/usernames.js). | done | line 40 |
| Logging in, signing up and recovering an account. | done | line 46 |
| Accounts from before recovery codes get one now. | done | line 95 |
| Push notifications are set up after login (Layout re-syncs the subscription; asking for permission needs a tap, see NotificationPrompt / Settings). | n/a (browser) | line 120 |
| Keyed: the same shape as the login form, so React would reuse its username box for the code box, and autoFocus only works on a box that's new. | n/a (browser) | line 199 |
| The server's terms of use (voicaw.com/terms/ unless it says): it refuses a sign-up without them. | done | line 387 |

### `components/PendingApproval.jsx`

**partial** · 95 lines · How often the page asks whether the account was approved, in case the websocket missed it.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/api.js`, `utils/ws-client.js`, `services/authService.js`

Verify: `npx vitest run src/components/PendingApproval.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Log out” | 62 | partial | unit |
| click | button “Withdraw my request” | 66 | done | unit |
| submit | form | 70 | done | by hand |
| change | password “Password” | 72 | done | unit |
| click | button “Cancel” | 86 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| PendingApproval > says the account waits, and opens the app once approved | done | unit |
| PendingApproval > logs out | partial | unit |
| PendingApproval > withdraws the request with the password, deleting the account | done | unit |
| What an account waiting for an admin's approval sees instead of the app (server/signups.js): it opens by itself once approved ('onApproved'). | done | line 12 |
| Offline, or declined meanwhile (the websocket logs out then). | partial | line 33 |

### `components/NotificationPrompt.jsx`

**n/a (browser)** · 55 lines · A one-line banner offering to turn on notifications (or, on iPhone/iPad in the browser, explaining they need the Home Screen app).

Needs: `contexts.js`, `i18n/index.js`, `services/pushService.js`

Verify: `npx vitest run src/components/NotificationPrompt.test.jsx`; `node e2e/errors.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Enable” | 44 | n/a (browser) | unit |
| click | button “Dismiss” | 48 | n/a (browser) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| NotificationPrompt > offers to enable notifications and does it on tap | n/a (browser) | unit |
| NotificationPrompt > explains the Home Screen requirement on iPhone/iPad in the browser | n/a (browser) | unit |
| NotificationPrompt > stays dismissed | n/a (browser) | unit |
| NotificationPrompt > shows nothing when notifications are on, off, blocked or unsupported | n/a (browser) | unit |
| Called straight from the click so iOS treats the permission request as user-initiated. | n/a (browser) | line 23 |

### `components/RecoveryPrompt.jsx`

**partial** · 34 lines · A one-line banner for accounts made before recovery codes, until they set one up.

Needs: `i18n/index.js`

Verify: `npx vitest run src/components/RecoveryPrompt.test.jsx`; `node e2e/errors.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Set up” | 24 | partial | unit |
| click | button “Dismiss” | 27 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| RecoveryPrompt > asks accounts without a recovery code to set one up, until dismissed | done | unit |
| RecoveryPrompt > stays hidden when there is a code, or before the profile says | done | unit |

### `components/TwoFactorAlert.jsx`

**partial** · 48 lines · Wrong two-factor codes were tried for this account (server/twoFactor.js): whoever did knew the password.

Needs: `hooks/useAuth.js`, `i18n/index.js`, `services/authService.js`, `components/Icon.jsx`

Verify: `npx vitest run src/components/TwoFactorAlert.test.jsx`; `node e2e/twofactoralert.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Change password” | 32 | partial | unit |
| click | button “Dismiss” | 42 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| TwoFactorAlert > warns about wrong two-factor codes until dismissed, everywhere | done | unit |
| TwoFactorAlert > Change password opens the password settings and clears it | partial | unit |
| TwoFactorAlert > shows nothing without failures, logged out, or while waiting for approval | done | unit |
| shown again next time: harmless | done | line 20 |

### `components/TermsGate.jsx`

**partial** · 50 lines · Instead of the app, once, for someone who hasn't accepted the current terms of use (from before there were any, or since they changed; server/terms.js): read them, agree, or log out.

Needs: `contexts.js`, `i18n/index.js`, `utils/api.js`

Verify: `npx vitest run src/components/TermsGate.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 38 | done | by hand |
| click | button “Agree and continue” | 42 | done | unit |
| click | button “Log out” | 45 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| accepting the terms of use > links the terms and agrees to the version shown, once ticked | done | unit |
| accepting the terms of use > stays when it could not be saved, and can log out instead | partial | unit |

### `AuthProvider.jsx`

**missing** · 109 lines · How long to wait before asking again when the server can't be reached.

Needs: `hooks/useAuth.js`, `utils/offlineMode.js`, `utils/loginToken.js`, `utils/api.js`, `services/logout.js`, `services/loginCookie.js`

Verify: `npx vitest run src/AuthProvider.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| AuthProvider > shows a loading state before the profile fetch resolves | missing | unit |
| AuthProvider > populates the user from a successful /profile response | missing | unit |
| AuthProvider > moves a token saved before the login cookie into the cookie, then forgets the token | missing | unit |
| AuthProvider > sets user to null when the response has no id | missing | unit |
| AuthProvider > sets user to null when the server refuses the saved login | missing | unit |
| AuthProvider > keeps the saved login and tries again while the server is out of reach | missing | unit |
| AuthProvider > opens offline from the offline copy, then says when the server is back | missing | unit |
| AuthProvider > in offline mode, forgets the login only when the API itself refuses it | missing | unit |
| AuthProvider > does not ask the server without a saved login | missing | unit |
| How long the profile may take: a server that takes connections but never answers (stuck, restarting) counts as unreachable, rather than leaving a blank page. | missing | line 11 |
| In offline mode, how often to look for the server again. | missing | line 14 |
| Only the server saying the login is no good ends the session (loginRejected). | missing | line 17 |
| Still loading because the server didn't answer (App says so while it retries). | missing | line 25 |
| A token saved before logins moved into the cookie goes there first (the same session). | missing | line 38 |
| Without the server, the offline copy's (services/offlineCopy.js): the app opens in offline mode, showing what this device saved, read-only. | missing | line 41 |
| Waiting for an admin's approval: the app shows only that (PendingApproval). | missing | line 55 |
| false: the terms of use must be accepted first (TermsGate). | missing | line 57 |
| Offline mode: once the server answers, OfflineBanner offers to reconnect. | missing | line 79 |

## Phase 7: Attachments, media and readers

Files in messages: pictures, videos, sounds, books, PDFs. Needs phases 1, 2, 3, 5.

### `utils/readerPosition.js`

**done** · 8 lines · What names an attachment for remembering where it was left in a reader (the EPUB reader's utils/epubPosition.js, the PDF reader's utils/pdfPosition.js): the file's own name in the store ('&lt;uuid>.bin'), from its address.

Native: `name_of` in `client/src/reading.rs`

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageFiles.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

### `hooks/useMediaCover.js`

**partial** · 15 lines · What covers a piece of media until it's clicked (MediaCover): 'Spoiler' if its sender marked it as one, else 'NSFW' if it's in an NSFW channel (NsfwChannelContext) and Settings → Content hasn't turned that off, else null.

Needs: `contexts.js`, `i18n/index.js`, `utils/preferences.js`

Native: spoilers; NSFW channels come with guilds (E3) and Settings → Content (E5)

Verify: no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageEmbeds.test.jsx`; on screen through `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`

### `components/VideoControls.jsx`

**done** · 208 lines · While dragging the seek bar, how often the video itself jumps along.

Needs: `i18n/index.js`, `utils/videoPlayer.js`, `components/Icon.jsx`

Native: `native/app/src/film/controls.rs`, `film/save.rs`

Verify: `node e2e/video.mjs`, `node e2e/videocorner.mjs`; no test of its own; through `src/components/FloatingVideo.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, pointermove, pointerup, pointercancel, pointerleave, keydown | span “Seek” | 66 | done | `compare/film.mjs` |
| click | button “Downloading {{name}} / Download {{name}}” | 115 | done | `compare/corner.mjs` |
| click | span `.video-controls` | 143 | done | `compare/film.mjs` |
| click | button “Play / Pause” | 146 | done | `compare/film.mjs` |
| click | button “Unmute / Mute” | 156 | done | `compare/film.mjs` |
| change | range “Volume” | 165 | done | `compare/film.mjs` |
| click | button “Pop out” | 183 | done | `compare/corner.mjs` |
| click | button “Exit full screen / Full screen” | 194 | done | `compare/film.mjs` |
| key | `Home` |  | done | `compare/film.mjs` |
| key | `End` |  | done | `compare/film.mjs` |

| Behaviour or edge case | Status | From |
|---|---|---|
| The controls under a playing video (the message's player, the corner's, a window's), all on one &lt;video> element: seek bar, play/pause, volume (kept per device,… | done | line 134 |

### `hooks/useMediaState.js`

**done** · 46 lines · HAVE\_FUTURE\_DATA: enough to carry on playing.

Needs: `utils/videoPlayer.js`

Native: `voicaw_video::Status`, which the player says itself

Verify: no test of its own; through `src/components/FloatingVideo.test.jsx`; on screen through `node e2e/videocorner.mjs`, `node e2e/video.mjs`

### `voice/popoutWindow.js`

**done** · 158 lines · A window of its own (Pop out, like Discord's) that this page draws into with a portal: the watched screen share (streamWindow.js) or Watch Together's player (watchPartyWindow.js).

Native: `app/src/own_window.rs`; Watch Together's: `app/src/watch_party/away.rs`.

Verify: `npx vitest run src/voice/popoutWindow.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `pagehide` on window |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| a pop-out window on a page of ours > opens the page, and draws into it only once it has loaded | n/a (browser) | unit |
| a pop-out window on a page of ours > gives up waiting when it's closed first | n/a (browser) | unit |
| Copies the page's stylesheets (and any added later: lazily loaded parts, Vite in development) and keeps &lt;html>'s theme attributes in step with the page's. | n/a (browser) | line 17 |
| Noticing it closed ('closed' is the only thing every browser reliably reports), and closing it when this page goes. | done | `compare/corner.mjs` |
| The same window again (one left open by an earlier copy of this page): start afresh. | n/a (browser) | line 89 |
| Our page loading in it: drawn into once it has (its document replaces the blank one the window starts with). | n/a (browser) | line 105 |
| The element drawn into, or null when it isn't open (or still loading). | n/a (browser) | line 150 |

### `services/videoWindow.js`

**done** · 25 lines · A video from a message in a window of its own (Pop out; voice/popoutWindow.js, like a stream's): a blank window that VideoPopout draws into.

Needs: `i18n/index.js`, `voice/popoutWindow.js`

Native: `native/app/src/film/window.rs`

Verify: no test of its own; through `src/components/FloatingVideo.test.jsx`; on screen through `node e2e/videocorner.mjs`, `node e2e/video.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The element the popped-out video is drawn into, or null when it isn't open. | done | `compare/corner.mjs` |

### `components/VideoPlayer.jsx`

**done** · 487 lines · Where the player is: its chat and message (from the page around it: the chat's 'data-chat-id' / 'data-chat-name', the row's 'data-msg-id') and the page's address in the app ('location': the router's, null outside one), for the corner's Go to message.

Needs: `contexts.js`, `i18n/index.js`, `utils/videoPlayer.js`, `services/floatingVideo.js`, `utils/mediaBox.js`, `components/Icon.jsx`, `services/attachmentCache.js`, `utils/formatBytes.js`, `components/VideoControls.jsx`, `hooks/useMediaState.js`, `utils/pipPrefs.js`, `services/videoWindow.js`

Verify: `node e2e/video.mjs`, `node e2e/videocorner.mjs`, `node e2e/webviewposter.mjs`; no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageFiles.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| keydown, pointerdown, pointermove, pointerleave | span `.video-player` | 395 | done | `compare/clip.mjs`, `compare/film.mjs` |
| click, doubleclick | span `.video-surface` | 420 | done | `compare/clip.mjs`, `compare/film.mjs` |
| click | button “Play {{name}}” | 424 | done | `compare/clip.mjs` |
| click | button “Retry” | 450 | done | `compare/clip.mjs` |
| click | button “Bring back” | 464 | done | `compare/corner.mjs` |
| listens | `fullscreenchange` on document |  | done | `compare/film.mjs` |

| Behaviour or edge case | Status | From |
|---|---|---|
| A video in a message, Discord style: the poster (or first frame) with a play button and its length, and, once played, our own controls (seek bar showing what's loaded, time,… | done | line 49 |
| The router's location (none in a test without one): read while this page is the one shown. | done | `compare/corner.mjs` |
| Its video is elsewhere: the element it holds, or, newly shown (back in its chat), the one with its file (it hasn't taken that back yet, and its own new element mustn't take the… | done | `compare/corner.mjs` |
| Lets the playing video go on in the corner (or a window). | done | `compare/corner.mjs` |
| The element this player made for itself (shown again while its video was away) isn't needed: out of the slot, so it can't sit over the playing one as a still frame. | n/a (browser) | line 141 |
| Shown again (you came back to its chat): its video comes back from the corner. | done | `compare/corner.mjs` |
| Only when it first shows. eslint-disable-next-line react-hooks/exhaustive-deps | n/a (browser) | line 163 |
| Going (another chat or page) while it plays: on in the corner. | done | `compare/corner.mjs` |
| Already elsewhere (or never taken back): not ours to stop, nor its file ours to let go. | done | `compare/corner.mjs` |
| Out of sight while playing, though still on the page: its whole chat (a phone's chat pane slid away to the list, a side chat closed) counts as leaving it; the player alone… | done | `compare/corner.mjs` |
| A pane slid off ends up touching the screen's edge, which still counts as intersecting (at 0): next to nothing showing is gone. | n/a (browser) | line 203 |
| The element in its place, with its source, once there is one (and while it's here). | n/a (browser) | line 229 |
| This player's own part in the element's events (while it's here, not elsewhere). | n/a (browser) | line 247 |
| Android's WebView gives a video without a poster its own (grey, with a play sign) and keeps it up, like any poster, until the video plays or seeks: a seek to the first instant… | n/a (phone) | line 257 |
| iPhones only put the video element itself full screen (with the system's controls). | n/a (phone) | |
| It fails: a decrypted copy that can't be read is downloaded again, one played from its address loaded once more after a second, both from the point it had got to and playing only if it was. Once by itself, then only by Retry. | done | `compare/clip.mjs`; `attachment/remote.rs` tests |
| "This video can't play…" only when its data can be had (`utils/mediaReachable.js`), else "Couldn't load this video" with Retry. The native decoder knows which it was: no second request needed. | done | `decoder/tests/player.rs` |
| A decrypted copy that's stuck waiting for 3 s is checked too. | n/a (browser) | videoerrors.mjs |
| Its decrypted file isn't let go of while its chat is open. | n/a (browser) | videoerrors.mjs |
| Clicking the picture plays or pauses. On a touch screen, a tap while the controls are hidden only shows them. | done | `compare/clip.mjs` |

### `components/VoiceMessage.jsx`

**done** · 221 lines · The voice message playing, so starting another pauses it.

Needs: `i18n/index.js`, `utils/videoPlayer.js`, `services/voiceMessage.js`, `components/Icon.jsx`

Verify: `node e2e/voicemessages.mjs`; no test of its own; through `src/components/Attachment.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Play voice message / Pause voice message” | 147 | done | `compare/voice.mjs` |
| pointerdown, pointermove, pointerup, pointercancel, keydown | span “Voice message position” | 157 | done | `compare/voice.mjs` |
| click | button “Playback speed {{rate}}×” | 183 | done | `compare/voice.mjs` |
| click | button “Download {{name}}” | 193 | done | `compare/media.mjs` |
| loadedmetadata, play, pause, ended, timeupdate, error | audio | 203 | done | `compare/voice.mjs` |
| key | `ArrowRight` |  | done | `compare/voice.mjs` |

| Behaviour or edge case | Status | From |
|---|---|---|
| A voice message in a message (as Discord's): play/pause, its waveform (filled as it plays; click or drag on it to go there, ← → keys), the time, and the speed (1×, 1.5×, 2×). | done | line 14 |
| While findDuration is reading to the end: its times aren't where it's playing. | n/a (native: nothing is read through first) | line 30 |
| The file loaded: find its length (a recording may not say), then play if asked to. | done | line 66 |
| Goes to 'fraction' of the way through (before it's loaded: once it is, and it plays). | done | line 103 |

### `components/SiteMediaGate.jsx`

**done** · 41 lines · Pictures shown since the app was opened, so they stay loaded when the list redraws.

Needs: `i18n/index.js`, `utils/privacy.js`, `components/Icon.jsx`, `utils/linkPreviews.js`

Native: the gate in `app/src/pictures/mod.rs`; `compare/media.mjs`, `compare/messages.mjs` (its scene `gates`)

Verify: `node e2e/linkpreviews.mjs`, `node e2e/embedprivacy.mjs`, `node e2e/webhooks.mjs`; no test of its own; through `src/components/Attachment.test.jsx`, `src/components/MessageEmbeds.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Show picture from {{site}}” | 27 | done | by hand |
| click | button “Show picture from {{site}}” | 35 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Another site's picture (a link preview's, an embed's, a link straight to one), held back while Settings → Privacy's "Show link previews" is off (utils/privacy): a box saying which… | done | line 11 |

### `components/Attachment.jsx`

**partial** · 553 lines · 'size' and 'hasThumbnail': an image too big to show whole (and with nothing smaller to show) is a file to download.

Native: `app/src/message_text/attached.rs`, `app/src/pictures`, `app/src/clip.rs`; `compare/attachments.mjs`, `media.mjs`, `viewer.mjs`, `film.mjs`, `reading.mjs`, `book.mjs`. NSFW channels come with guilds (E3)

Needs: `contexts.js`, `i18n/index.js`, `utils/privacy.js`, `utils/saveFile.js`, `utils/pdf.js`, `services/attachmentCrypto.js`, `utils/attachmentMarkup.js`, `utils/epub.js`, `utils/mediaBox.js`, `utils/mediaDimensions.js`, `components/Icon.jsx`, `services/attachmentCache.js` and 11 more

Verify: `npx vitest run src/components/Attachment.test.jsx`; `node e2e/largeuploads.mjs`, `node e2e/pdfreader.mjs`, `node e2e/thumbnails.mjs`, `node e2e/attachmenttypes.mjs` (and 3 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Download {{name}}” | 50 | done | by hand |
| click | button “Open {{name}} / Read {{name}}” | 101 | done | by hand |
| error | img `.attachment-media` | 137 | done | thumbnails.mjs |
| error, click, keydown | img `.attachment-media` | 140 | done | thumbnails.mjs |
| error | img `.attachment-media` | 173 | done | thumbnails.mjs |
| click | button “Show GIF” | 494 | done | unit |
| error | img `.attachment-media` | 510 | done | thumbnails.mjs |
| key | `Enter` |  | done | by hand |
| key | Space |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Attachment > waits for Show before loading a GIF when Settings → Privacy says not to show GIFs | done | unit |
| Attachment > shows a GIF from the picker in its final size, without telling the GIF site where | done | unit |
| Attachment > renders legacy / external image URLs as a plain image without decrypting | done | unit |
| Attachment > treats an "attachment" on another site as that site's picture: not decrypted, held back by the privacy option | done | unit |
| Attachment > decrypts and shows an encrypted image inline | done | unit |
| Attachment > shows a big image's thumbnail, downloading nothing of the image itself | done | unit |
| Attachment > shows the image itself when its thumbnail can't be had, or it's already decrypted | done | unit |
| Attachment > shows an already-decrypted attachment immediately, with no loading state | partial | its place is kept, empty for a moment while it's decoded |
| Attachment > reserves the final size while loading when the dimensions are known | done | unit |
| Attachment > limits tall media by height when reserving space | done | unit |
| Attachment > shows a video as its poster, length and size, downloading nothing else until played | done | unit |
| Attachment > streams a video through the service worker when it can | done | by parts of the file: `compare/video.mjs` |
| Attachment > downloads the whole video when played if it cannot stream (an older video, no service worker) | done | unit |
| Attachment > falls back to the whole file when streaming fails, and says so when the browser cannot play it | n/a (browser) | no service worker |
| Attachment > downloads a video to save it, with the decrypted file | done | unit |
| Attachment > shows other files as a download box and only fetches when downloading | done | unit |
| Attachment > falls back to a download box when an image fails to decrypt | done | unit |
| Attachment > shows a pending message attachment from its local preview | done | unit |
| Attachment > blurs a spoiler image until clicked, keeping it out of the image viewer until then | done | unit |
| Attachment > covers a spoiler video (its poster blurred) until clicked | done | unit |
| Attachment > covers a pending message's spoiler too | done | unit |
| in an NSFW channel > covers an image with "NSFW" until clicked, out of the image viewer until then | missing | with guilds (E3) |
| in an NSFW channel > gives a spoiler just the one cover, labelled Spoiler | missing | with guilds (E3) |
| in an NSFW channel > covers GIFs, other sites' images and videos too | missing | with guilds (E3) |
| in an NSFW channel > shows media straight away with Settings → Content's blur off, but not spoilers | missing | with guilds (E3) |
| books > shows a book's cover, loaded from its thumbnail, with Read and Download | done | unit |
| books > shows a book without a cover (an older app sent it) as a book, by type or by name | done | unit |
| books > gives other files no Read button, and books none where there is no reader | done | unit |
| books > covers a spoiler book's cover until clicked | done | unit |
| books > shows a pending book from the local file, with the cover read when it was attached | done | unit |
| PDFs > shows its first page and number of pages, with Open and Download | done | unit |
| PDFs > says "1 page", and only the size when the count is unknown | done | unit |
| PDFs > treats a .pdf with no type as a PDF | done | unit |
| PDFs > covers a spoiler PDF's first page until clicked | done | unit |
| PDFs > shows a pending PDF from the local file | done | unit |
| PDFs > shows a placeholder label when a draft placeholder has no local file | done | unit |
| A file box's second line: its size, or how its download is going. | done | line 37 |
| A book (EPUB reader in docs/uploads.md) or a PDF (PDF reader): its cover or first page, if the sender's app sent one (the attachment's thumbnail; 'coverPending' while it loads),… | done | line 77 |
| Which reader a file opens in, if any: 'epub', 'pdf' or null. | done | line 116 |
| An image in a message; clicking (or Enter) opens it in the full-screen viewer, along with the message's other images. | done | line 130 |
| An image, behind a cover (MediaCover) if it's a spoiler or in an NSFW channel. | partial | NSFW channels with guilds (E3) |
| A video (VideoPlayer), likewise; covered, it's its poster (blurred), without controls. | done | line 180 |
| An encrypted video: nothing but its poster is downloaded until it's played. | done | line 248 |
| Streaming failed (not the video itself): download it whole instead. | n/a (browser) | no service worker |
| The player lets go of a streaming URL once nothing plays it (it may play on in the corner after this message has gone). | n/a (browser) | line 288 |
| A voice message (services/voiceMessage.js): downloaded and decrypted whole when it's first played (a minute is about 360 KB). | done | line 304 |
| An encrypted book or PDF ('kind' 'epub' or 'pdf'): its cover or first page (the thumbnail, 'p=', small, loaded straight away), and the file itself downloaded and decrypted whole… | done | line 319 |
| What an encrypted image shows in the chat, synchronously if it's at hand: the file itself if it's already decrypted (the sender's own, or opened in the viewer), else its thumbnail. | partial | its place is kept, empty for a moment while it's decoded |
| A big image has a thumbnail ('p=') and shows that: the file itself downloads only when it's opened in the viewer, saved or copied. | done | line 383 |
| Images load as soon as they're rendered; other files only on request. | done | line 415 |
| Always the file itself, never the thumbnail. | done | line 421 |
| Still decrypting, but already one of the message's images in the viewer. | done | line 449 |
| GIFs shown since the app was opened, so they stay loaded when the list redraws. | done | line 471 |
| A GIF from the picker, loaded from Klipy, or a GIF site's link's ('site': its name; a guild link preview, MessageEmbeds). | done | line 474 |
| Another site's image (a GIF, a plain link, a link preview's: LinkMedia), covered in an NSFW channel. | partial | NSFW channels with guilds (E3) |

### `components/AudioPlayer.jsx`

**done** · 133 lines · A sound sent as a file (`docs/uploads.md`, Audio files): name, size, play, a seek bar, the time, speed, volume and download. In master since 2026-12-31.

Native: `app/src/sound_player.rs`, `app/src/track.rs`; `node native/compare/sounds-sent.mjs`, `node native/compare/voice.mjs` (one that can't be had).

Verify: `npx vitest run src/components/AudioPlayer.test.jsx`; `node e2e/audiofiles.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Play / Pause” |  | done | unit |
| click | button “Download” |  | done | audiofiles.mjs |
| click, drag, ← → | slider “Position in …” |  | done | audiofiles.mjs |
| click | button “Playback speed” (1×, 1.5×, 2×) |  | done | unit |
| click | button “Mute / Unmute” |  | done | audiofiles.mjs |
| change | range “Volume” (the videos') |  | done | audiofiles.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| Nothing is loaded before Play; then its length and time are shown | done | unit |
| Downloads it whole where streaming is not available, or fails | n/a (it's always streamed) | unit |
| Is a file to download when it turns out not to play | done | unit |
| Never offers a player for a format that can't be played (WMA; AIFF) | done | unit |
| Says so and tries again when the download fails | done | unit |
| A webhook's or bot's sound (`MessageFiles.jsx`) has the same player | done | unit |
| One at a time with voice messages: either pauses the other | done | unit |
| Stops when its message goes | done | `docs/uploads.md` |

### `hooks/useAudioPlayer.js`

**done** · 236 lines · Playing a sound, shared by voice messages and audio files.

Native: `app/src/track.rs`; `node native/compare/voice.mjs`, `node native/compare/sounds-sent.mjs`.

Verify: through `AudioPlayer.test.jsx` and `VoiceMessage.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| Loading, streaming, starting again whole, the seek bar and the speed, for both kinds | done | `hooks/useAudioPlayer.js` |

### `utils/audioFile.js`

**done** · 53 lines · Which files are sounds with a player.

Native: `client/src/attachment/kind.rs` (`is_sound`: the types Chrome says it plays, but not playlists), `app/src/attaching.rs`; `node native/compare/attaching.mjs`.

Verify: `npx vitest run src/utils/audioFile.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| audioType > knows the formats by the names systems give them | done | unit |
| audioType > goes by the name when the type says nothing | done | unit |
| audioType > is null for anything else, whatever its name | done | unit |
| playableAudioType leaves out what can't be played | done | unit |
| An attached sound's length is read and sent as `d=`, like a video's | done | `utils/mediaDimensions.js` |

### `utils/rehypeOwnLines.js`

**done** · 21 lines · File boxes, players and voice messages are on a line of their own.

Native: `app/src/message_text/words.rs` (`beside`), `attached.rs` (`is_alone`); `node native/compare/sounds-sent.mjs`.

Verify: `npx vitest run src/utils/rehypeOwnLines.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| Drops the space or line break beside an attachment | done | unit |
| Keeps blank lines someone typed, and text without attachments | done | unit |

### `components/YouTubeViewer.jsx`

**n/a (phone)** · 64 lines · A phone's YouTube player (UrlPreviews.jsx): full screen over the app, like the image viewer, so the chat itself never holds YouTube's frame (touches on it would never reach our page, and swipes starting on it couldn't move the panes).

Needs: `i18n/index.js`, `utils/saveFile.js`, `components/Icon.jsx`

Verify: `node e2e/youtubeviewer.mjs`, `node e2e/docs.mjs`, `node e2e/draftviewer.mjs`, `node e2e/botimages.mjs` (and 6 more scripts that touch it); no test of its own; through `src/components/UrlPreviews.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Open on YouTube” | 42 | n/a (phone) | by hand |
| click | button “Close” | 45 | n/a (phone) | youtubeviewer.mjs |
| click | div `.youtube-viewer-stage` | 50 | n/a (phone) | by hand |
| listens | `keydown` on window |  | n/a (phone) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Keys go to the viewer only, before the composer's Escape-cancels-reply sees them. | n/a (phone) | line 16 |
| Focus moves into the viewer (so typing doesn't go to the message box) and back after. | n/a (phone) | line 28 |

### `components/LinkMedia.jsx`

**partial** · 55 lines · Pictures and videos straight from other sites: a link to one, or a guild link preview's.

Needs: `utils/privacy.js`, `utils/mediaBox.js`, `hooks/useMediaCover.js`, `components/VideoPlayer.jsx`, `components/MediaCover.jsx`, `utils/linkPreviews.js`, `components/SiteMediaGate.jsx`, `components/Attachment.jsx`

Native: `preview.rs`, `Clip::of_site`; `compare/media.mjs`, `viewer.mjs`. A video of another site's was never played: only the public internet is asked, and the checks have none

Verify: no test of its own; through `src/components/MessageEmbeds.test.jsx`, `src/components/UrlPreviews.test.jsx`; on screen through `node e2e/linkpreviews.mjs`, `node e2e/webhooks.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Opens in the image viewer; a link that isn't a picture after all (or is gone) draws nothing. | done | line 17 |
| Our video player; 'poster' (another site's picture) only while the setting is on. | partial | not played from another site yet |

### `components/RemovableEmbed.jsx`

**done** · 26 lines · A link preview with Discord's X beside it, showing while it's hovered (desktop; on a phone the action sheet's "Remove previews" does it).

Needs: `i18n/index.js`, `components/Icon.jsx`

Native: `MessageText::removable` (`message_text/preview.rs`)

Verify: `node e2e/linkpreviews.mjs`; no test of its own; through `src/components/MessageEmbeds.test.jsx`, `src/components/UrlPreviews.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Remove previews” | 14 | done | linkpreviews.mjs |

### `components/UrlPreviews.jsx`

**partial** · 131 lines · Videos played since the app was opened, so they stay loaded when the list redraws.

Uses, from later phases: `components/guild/InviteEmbed.jsx` (8), `components/events/EventEmbed.jsx` (11). Leave those parts out until then.

Needs: `contexts.js`, `i18n/index.js`, `utils/privacy.js`, `components/Icon.jsx`, `hooks/useBackCloses.js`, `utils/inviteLinks.js`, `hooks/useMediaCover.js`, `components/MediaCover.jsx`, `utils/youtube.js`, `utils/linkPreviews.js`, `components/YouTubeViewer.jsx`, `components/LinkMedia.jsx` and 1 more

Native: YouTube: `app/src/web_player.rs`, `node native/compare/playing.mjs`; a thumbnail until it's pressed. On Windows its helper is tested by GitHub; nobody has seen it in the app there.

Verify: `npx vitest run src/components/UrlPreviews.test.jsx`; `node e2e/embedprivacy.mjs`, `node e2e/youtubeviewer.mjs`, `node e2e/linkpreviews.mjs`, `node e2e/previewprivacy.mjs` (and 1 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Play YouTube video” | 39 | done | unit |
| click | button “Play YouTube video” | 77 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| UrlPreviews > finds YouTube video ids in watch, share and shorts links | done | unit |
| UrlPreviews > embeds each video once | done | unit |
| UrlPreviews > waits for Play before loading anything from YouTube when Settings → Privacy says so | done | unit |
| UrlPreviews > shows no YouTube player or other site's media when Settings → Privacy turns link previews off | done | unit |
| UrlPreviews > covers a video in an NSFW channel, loading nothing from YouTube until uncovered | missing | with guilds (E3) |
| UrlPreviews > leaves links in code, spoilers and &lt;…> alone | done | unit |
| links straight to pictures and videos > shows them in encrypted chats, from the site, without a referrer | done | unit |
| links straight to pictures and videos > leaves them to the server's link previews in guilds | missing | with guilds (E3) |
| links straight to pictures and videos > drops a picture that fails to load | done | unit |
| links straight to pictures and videos > waits for Show (or Play) when Settings → Privacy says so | done | `compare/media.mjs` |
| on a phone > shows the thumbnail in the message and plays the video full screen when tapped | n/a (phone) | unit |
| on a phone > closes with X, Escape or the back button | n/a (phone) | unit |
| on a phone > keeps to the placeholder when Settings → Privacy says so, and plays full screen from it | n/a (phone) | unit |
| A YouTube player, from youtube-nocookie.com (no cookies until the video is played). | done | line 22 |
| Embeds the app makes itself for links in a message (those utils/linkPreviews 'linksIn' finds): Voicaw guild invites and YouTube videos and, in an end-to-end encrypted chat… | partial | invites and events with guilds (E3) |

### `components/MessageEmbeds.jsx`

**partial** · 140 lines · Links in embeds open in a new tab, telling the site nothing about where they came from.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/privacy.js`, `hooks/useMediaCover.js`, `components/MediaCover.jsx`, `components/SiteMediaGate.jsx`, `components/Attachment.jsx`, `components/LinkMedia.jsx`, `components/RemovableEmbed.jsx`

Native: a sender's embeds in `app/src/message_text/panel.rs`, link previews in `preview.rs`; `compare/bots.mjs`, `messages.mjs`. Webhooks' and the server's previews in a guild come with E3

Verify: `npx vitest run src/components/MessageEmbeds.test.jsx`; `node e2e/linkpreviews.mjs`, `node e2e/webhooks.mjs`, `node e2e/dmlinkpreviews.mjs`, `node e2e/previewprivacy.mjs` (and 3 more scripts that touch it)

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageEmbeds (link previews) > draws a page's card, its text as plain text | done | unit |
| MessageEmbeds (link previews) > shows a picture link as the picture and a video link as a player | done | unit |
| MessageEmbeds (link previews) > holds other sites' pictures back when Settings → Privacy says so, the text still showing | done | unit |
| MessageEmbeds (link previews) > hides link previews, not the sender's own embeds, when Settings → Privacy turns them off | done | unit |
| MessageEmbeds (link previews) > doesn't hold back a webhook embed's picture that is one of its own files | partial | with guilds (E3) |
| MessageEmbeds (link previews) > sizes the author and footer icons by the embed's icon\_size, else leaves it to the stylesheet | done | unit |
| An image from the embed: another site's ('external': loaded straight from it, no referrer; held back by SiteMediaGate while Settings → Privacy says so) or a file sent with the… | done | line 17 |
| One of Discord's embeds (a webhook's or a bot's, or a link preview's card): coloured bar, provider, author, title, description (markdown, or plain text without 'renderMarkdown'),… | done | line 48 |
| A link preview (server/linkPreviews.js): a link straight to a picture or a video shows just that, a GIF site's page its GIF ('gifv', server/gifLinks.js, as a GIF from the picker),… | done | unit + compare/channel.mjs |
| A message's embeds. 'renderMarkdown(text)' draws markdown as the message's own text is drawn; 'ownUrls': the message's own files (an embed showing one isn't another site's… | done | line 122 |

### `components/MessageFiles.jsx`

**done** · 126 lines · Files a webhook sent with a message (Discord's 'attachments'; plain files in our object store, not encrypted, like the rest of a guild): images, videos and sounds inline, anything else a download box (a book or PDF in our store with Read or Open beside it).

Needs: `contexts.js`, `i18n/index.js`, `utils/saveFile.js`, `utils/pdf.js`, `services/attachmentCrypto.js`, `utils/epub.js`, `utils/mediaBox.js`, `components/Icon.jsx`, `utils/imageGallery.js`, `utils/readerPosition.js`, `hooks/useMediaCover.js`, `components/VideoPlayer.jsx` and 1 more

Native: `app/src/message_text/enclosed.rs`; `compare/bots.mjs`. A sound has the player of sounds sent as files (`app/src/sound_player.rs`; `compare/sounds-sent.mjs`).

Verify: `npx vitest run src/components/MessageFiles.test.jsx`; `node e2e/botimages.mjs`, `node e2e/webhooks.mjs`, `node e2e/webviewposter.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Open / Read” | 117 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageFiles > opens a bot's image in the image viewer, with the message's other images | done | unit |
| MessageFiles > leaves a Ctrl or middle click to the browser (a new tab) | n/a (browser) | unit |
| MessageFiles > stays a plain link without a viewer | n/a (browser) | unit |
| MessageFiles > lets a bot's book in our store be read, but not one on another site | done | unit |
| MessageFiles > lets a bot's PDF in our store be opened, but not one on another site | done | unit |

### `utils/linkCleaner.js`

**done** · 23 lines · Taking tracking parameters out of links (Settings → Privacy → Remove tracking from pasted links; services/linkRules.js decides which rules and when).

Rust: `client/core/src/link_cleaner.rs`. The JS file only passes calls on. The page's own `RegExp` and `URL` are used on purpose, so the list's rules mean what they mean in JavaScript.

Verify: `cargo test -p voicaw-core link_cleaner`; `npx vitest run src/utils/linkCleaner.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| cleanLink > takes out tracking and keeps what the link needs | done | unit |
| cleanLink > leaves alone what it has nothing to take out of, exactly as written | done | unit |
| cleanLink > follows hosts, exclusions, address patterns, regexes, 'every parameter' and exceptions | done | unit |
| cleanLink > runs the list's regexes as JavaScript does, and reads hosts as the browser does | done | unit |
| cleanLink > skips rules that make no sense | done | unit |
| cleanLinksInText > cleans every link but those in code, keeping punctuation after them | done | unit |
| cleanLinksInText > gives back text without links as it was | done | unit |
| Lists of rules as one ruleset ('cleanLink' and 'cleanLinksInText' take it). | done | line 7 |
| The link without its tracking parameters (unchanged if it has none, or isn't a link). | done | line 13 |

### `utils/linkRulesBuiltIn.js`

**done** · 32 lines · Our own tracking parameters, in utils/linkCleaner.js's rule format: always used with the server's downloaded list (server/linkRules.js), and alone when there's none (offline, a server that doesn't have it, an admin turned it off).

Native: `client/src/links.rs`; a test compares them with this file.

Verify: no test of its own; through `src/services/linkRules.test.js`; on screen through `node e2e/share.mjs`, `node e2e/forward.mjs`

### `services/linkRules.js`

**partial** · 83 lines · Remove tracking from pasted links (Settings → Privacy 'cleanLinks', off by default): which rules, and keeping them up to date.

Needs: `utils/privacy.js`, `utils/api.js`, `utils/linkCleaner.js`, `utils/linkRulesBuiltIn.js`

Native: `client/src/links.rs`, `app/src/links.rs`. `node native/compare/direct.mjs`. Asking at once when it is turned on comes with its setting (E5).

Verify: `npx vitest run src/services/linkRules.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| services/linkRules > does nothing while the setting is off | done | unit |
| services/linkRules > uses the built-in rules, then adds the server's list, kept on the device | done | unit |
| services/linkRules > drops the list when an admin turned it off, and keeps it when the server fails | done | unit |
| Asks the server for its list when the last check is over 12 hours old (or 'force'). | partial | or 'force': with its setting (E5) |
| Imported here so the editor doesn't load the API client until it's needed. | n/a | line 50 |
| The server hasn't downloaded it yet: ask again next time. | done | line 60 |
| Older servers don't have it; offline, the copy we have does. | done | line 63 |
| Pasted text with its links cleaned, when the setting is on (and a check for newer rules). | done | `compare/direct.mjs` |

### `components/FloatingVideo.jsx`

**done** · 267 lines · The corner's size for a video of this shape: as wide as the other corner players, never taller than a 4:3 one.

Needs: `contexts.js`, `i18n/index.js`, `services/cornerSlot.js`, `utils/videoPlayer.js`, `services/floatingVideo.js`, `components/Icon.jsx`, `components/VideoControls.jsx`, `hooks/useMediaState.js`, `services/videoWindow.js`

Native: `native/app/src/film/away.rs`, `own_window.rs`, `corner_slot.rs`

Verify: `npx vitest run src/components/FloatingVideo.test.jsx`; `node e2e/videocorner.mjs`, `node e2e/video.mjs`, `node e2e/webviewposter.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| keydown | div “Video: {{name}}” | 154 | done | `compare/corner.mjs` |
| click | button “Go to message” | 169 | done | `compare/corner.mjs` |
| click | button “Pop out” | 174 | done | `compare/corner.mjs` |
| click | button “Close” | 178 | done | `compare/corner.mjs` |
| pointermove, pointerleave | span `.video-player` | 183 | done | `compare/corner.mjs` |
| click, doubleclick | span `.video-surface` | 195 | done | `compare/corner.mjs` |
| listens | `fullscreenchange` on doc |  | done | `compare/corner.mjs` |
| listens | `play` on element |  | done | `compare/corner.mjs` |

| Behaviour or edge case | Status | From |
|---|---|---|
| a video playing on in the corner > moves the same playing element to the corner when its message goes, never pausing it | done | `compare/corner.mjs` |
| a video playing on in the corner > Go to message opens its chat at that message | done | `compare/corner.mjs` |
| a video playing on in the corner > comes back into its message, still playing, when that shows again | done | `compare/corner.mjs` |
| a video playing on in the corner > Close stops it and lets go of its file | done | `compare/corner.mjs` |
| a video playing on in the corner > a paused video just stops, as before | done | `compare/corner.mjs` |
| a video playing on in the corner > stops instead with the setting off | done | `compare/corner.mjs` |
| a video playing on in the corner > stops while a stream or Watch Together has the corner (first come, first served) | done | with calls (E2) |
| a video playing on in the corner > starting another video replaces it | done | `compare/corner.mjs` |
| A video from a message playing on away from it (services/floatingVideo.js): 'corner' small in the corner, with its name, Go to message, Pop out and Close; 'popout' filling its own… | done | `compare/corner.mjs` |
| The corner holds the element itself; a window shows a copy of its picture, or, when the browser won't copy it (another site's video), holds it too (it reloads there, carrying on… | done | one player, drawn wherever it is |
| Still floating, just not here (moved to a window, the corner taken back): it waits in the page, playing. | done | `compare/corner.mjs` |
| Playing it here is still playing it (one video at a time). | done | `compare/corner.mjs` |
| The corner's video (Layout's .corner-players), while it has the corner. | done | `compare/corner.mjs` |
| The popped-out video's window: drawn into while it's there, closed once it isn't; closing it by hand brings the video back (its message, or the corner). | done | `compare/corner.mjs` |

### `hooks/useDeviceMedia.js`

**n/a (phone)** · 103 lines · Thumbnails already made this session, by uri (data: URLs, a few KB each).

Needs: `utils/android.js`

Verify: no test of its own; through `src/components/AttachPanel.test.jsx`; on screen through `node e2e/attachpanel.mjs`, `node e2e/draftviewer.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A data: URL of 'item''s thumbnail, made once its tile ('ref') scrolls near view; null until then. | n/a (phone) | line 9 |
| The phone's photos and videos, newest first, for the + panel's grid. | n/a (phone) | line 39 |
| Checked each time the panel opens: access can change in Android's settings meanwhile, and new photos may have been taken. | n/a (phone) | line 78 |

### `components/AttachPanel.jsx`

**n/a (phone)** · 165 lines · How close to the grid's end (px) the next page of photos loads.

Needs: `i18n/index.js`, `utils/android.js`, `utils/videoPlayer.js`, `components/Icon.jsx`, `hooks/useSheetDrag.js`, `hooks/useDeviceMedia.js`

Verify: `npx vitest run src/components/AttachPanel.test.jsx`; `node e2e/attachpanel.mjs`, `node e2e/draftviewer.mjs`, `node e2e/timestamps.mjs`, `node e2e/composerback.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.attach-tile` | 30 | n/a (phone) | attachpanel.mjs |
| click | button “Shrink / Full screen” | 100 | n/a (phone) | by hand |
| scroll | div `.attach-panel-grid` | 107 | n/a (phone) | attachpanel.mjs |
| click | button “Camera” | 108 | n/a (phone) | unit |
| click | button “Photos” | 113 | n/a (phone) | unit |
| click | button “Open settings / Allow access” | 121 | n/a (phone) | unit |
| click | button “Choose more” | 130 | n/a (phone) | unit |
| click | button “Photos” | 137 | n/a (phone) | unit |
| click | button “Poll” | 141 | n/a (phone) | unit |
| click | button “Thread” | 146 | n/a (phone) | unit |
| click | button “Files” | 151 | n/a (phone) | unit |
| click | button “Timestamps” | 155 | n/a (phone) | attachpanel.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| AttachPanel > asks for the photos, then lists them; refused, it points at Android settings | n/a (phone) | unit |
| AttachPanel > attaches a photo when tapped and takes it back when tapped again | n/a (phone) | unit |
| AttachPanel > offers choosing more when only some photos are allowed | n/a (phone) | unit |
| AttachPanel > on the web: camera and the photo picker instead of a grid, and the bar | n/a (phone) | unit |
| AttachPanel > has no Thread button where threads can’t be started | n/a (phone) | unit |
| Mobile: the + button's panel, docked where the keyboard would be ('height', like the emoji panel; swiped or tapped up to full screen). | n/a (phone) | line 46 |
| Asked once and still refused: Android won't ask again, only its settings can allow it. | n/a (phone) | line 58 |

### `components/AttachmentTray.jsx`

**done** · 81 lines · Thumbnails of the attachments referenced in the message being composed.

Native: `app/src/tray.rs`; `compare/tray.mjs`, `media.mjs`, `viewer.mjs`: opening its pictures

Needs: `contexts.js`, `i18n/index.js`, `utils/pdf.js`, `components/Icon.jsx`, `utils/formatBytes.js`

Verify: `npx vitest run src/components/AttachmentTray.test.jsx`; `node e2e/draftviewer.mjs`, `node e2e/attachpanel.mjs`, `node e2e/drafts.mjs`, `node e2e/epubreader.mjs` (and 5 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “View {{name}}” | 29 | done | by hand |
| click | button “Remove spoiler from {{name}} / Mark {{name}} as spoiler” | 54 | done | by hand |
| click | button “Remove {{name}}” | 67 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| AttachmentTray > offers the spoiler toggle for images and videos only | done | unit |
| AttachmentTray > shows a marked draft blurred, labelled, with the toggle pressed | done | unit |
| AttachmentTray > opens a clicked image in the viewer, with the tray's other images | done | unit |
| A book's cover or a PDF's first page (useAttachmentDrafts), read from it when it was attached. | done | line 43 |

### `components/VoiceRecorder.jsx`

**done** · 206 lines · How far a hold slides to cancel (left) or to lock (up), in pixels.

Native: `app/src/recorder.rs`: the bar; the button that's held is a phone's. `compare/recording.mjs`, `media.mjs`

Needs: `i18n/index.js`, `utils/videoPlayer.js`, `services/voiceMessage.js`, `components/Icon.jsx`, `components/VoiceMessage.jsx`

Verify: `node e2e/voicemessages.mjs`, `node e2e/keyboard.mjs`; no test of its own; through `src/components/Composer.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, pointermove, pointerup, pointercancel, contextmenu, click | button “Record a voice message” | 85 | n/a (phone) | voicemessages.mjs |
| click | button “Delete recording” | 161 | done | voicemessages.mjs |
| click | button “Stop recording” | 180 | done | voicemessages.mjs |
| click | button “Send voice message” | 192 | done | voicemessages.mjs |
| key | `Escape` |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A phone's mic button, right of the emoji button while the box is empty (Discord's): hold to record, let go to send; slide left to cancel, up to lock (then it records on its own,… | n/a (phone) | line 18 |
| the message box keeps (or doesn't get) the focus | n/a (phone) | line 42 |
| The finger taken away by the phone (leaving the app does this, before the page is hidden): locked, so the recording is kept (and stopped if the app was left), never sent. | n/a (phone) | line 68 |
| A keyboard (or a screen reader's tap) records on its own instead: no hold. | n/a (phone) | line 95 |
| What the message box shows while a voice message is recorded (in its place). | done | line 113 |

### `hooks/useAttachmentDrafts.js`

**done** · 232 lines · Files attached to the message being composed.

Native: `client/src/chat/files.rs` (`chat::tests::files_go_with_a_message`), `app/src/composer_files.rs`; `compare/tray.mjs`, `media.mjs`

Needs: `contexts.js`, `i18n/index.js`, `services/chunkedAttachment.js`, `utils/pdf.js`, `services/attachmentCrypto.js`, `services/draftStore.js`, `utils/epub.js`, `utils/fileTypeFromName.js`, `services/attachmentUpload.js`, `utils/mediaDimensions.js`, `utils/formatBytes.js`

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The ids of the drafts now attached (right after 'chatId' changed, those brought back). | done | line 53 |
| Record image/video sizes (sent in the attachment URL) so receivers can reserve the right space before the file loads; for videos also the duration and a poster, for big images a… | done | line 85 |
| A book's cover or a PDF's first page, shown in the tray and the message while it's sent. | done | line 93 |
| A recorded voice message (services/voiceMessage.js) as a draft of its own: never in the box nor the tray, as it's sent straight away as its own message. | done | line 103 |
| Marks an image or video as a spoiler (or not): it's sent blurred until clicked. | done | line 119 |
| On send: the drafts the text still references ('ids') go with the message; the rest (their placeholders were deleted) are dropped. | done | line 130 |
| The final attachment URL has a fixed shape (see attachmentCrypto/attachmentUpload), so a same-length stand-in lets us check the message length before uploading anything. | done | line 139 |
| Sent before its size and poster or thumbnail were read (a video on a slow phone): wait for them, so others still get them. | done | line 170 |
| The device's file chooser; 'accept' limits it (image/\*,video/\* is a phone's photo picker), 'capture' takes a new photo with the camera instead. | done | line 200 |
| The attribute: Chrome has no 'capture' property to set. | n/a (phone) | line 207 |

### `hooks/useVoiceRecording.js`

**partial** · 130 lines · A voice message being recorded in the message box (services/voiceMessage.js).

Native: `app/src/recorder.rs`; `compare/recording.mjs`, `media.mjs`.

Needs: `i18n/index.js`, `utils/keepScreenOn.js`, `services/voiceMessage.js`

Verify: `npx vitest run src/hooks/useVoiceRecording.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `visibilitychange` on document |  | n/a (phone) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| useVoiceRecording > on a phone, leaving the app stops the recording and keeps it to listen to | n/a (phone) | unit |
| useVoiceRecording > keeps the screen on while recording, and lets it go once stopped | done | with calls (E2) |
| useVoiceRecording > on a computer, recording carries on out of sight | done | unit |
| Each start gets a number, so a start still waiting for the microphone can tell it was cancelled meanwhile. | done | line 23 |
| Stopped: the take, to listen to before sending. | done | line 40 |
| The longest there is: stopped, to be sent (or not). | partial | 20 minutes: not waited for |
| Sends what's recorded (stopping first if it's still going). | done | line 84 |
| A phone's hold let go (not locked): sent, unless it was too short to be anything (or the microphone wasn't there yet). | n/a (phone) | line 95 |
| The screen kept on while recording: a phone's screen timing out (someone talking into a locked recording touches nothing) hides the page, which stops it below. | done | with calls (E2) |

### `components/ImageViewer.jsx`

**done** · 510 lines · A press that moves less than this, and lifts sooner than TAP\_MS, is a tap.

Needs: `hooks/useAuth.js`, `contexts.js`, `i18n/index.js`, `utils/saveFile.js`, `components/Icon.jsx`, `utils/formatBytes.js`, `utils/imageActions.js`, `utils/imageZoom.js`, `utils/swallowNextClick.js`, `components/ImageMenu.jsx`, `hooks/useImageSrc.js`

Native: `native/app/src/viewer`. `node native/compare/viewer.mjs`. One that can't be read wasn't tried.

Verify: `npx vitest run src/components/ImageViewer.test.jsx`; `node e2e/docs.mjs`, `node e2e/draftviewer.mjs`, `node e2e/viewerclose.mjs`, `node e2e/imagemenu.mjs` (and 6 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, pointermove, pointerup, pointercancel, contextmenu | div `.image-viewer-stage` | 266 | done | unit |
| load | img `.image-viewer-image` | 285 | done | unit |
| click | button “Image {{number}}: {{name}}” | 320 | done | by hand |
| click | button “Zoom out” | 404 | done | by hand |
| click | button “Fit to screen” | 413 | done | by hand |
| click | button “Zoom in” | 422 | done | by hand |
| click | button “Save” | 431 | done | unit |
| click | button “Open in new tab” | 441 | done | unit |
| click | button “Close” | 451 | done | unit |
| click | button “Previous image” | 475 | done | unit |
| click | button “Next image” | 485 | done | unit |
| listens | `wheel` on el |  | done | by hand |
| listens | `keydown` on window |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| ImageViewer > opens a clicked image full screen, with its name and size | done | unit |
| ImageViewer > saves and opens the decrypted image | done | unit |
| ImageViewer > right-clicking the image opens its menu (no link: it's encrypted); Escape closes only the menu | done | unit |
| ImageViewer > closes on a tap beside the image, and that tap's click doesn't open the picture behind | done | unit |
| ImageViewer > closes on Escape without the composer also seeing it | done | unit |
| ImageViewer > closes with the back button, staying on the same page | done | unit |
| ImageViewer > removes its history entry when closed from the viewer | done | unit |
| ImageViewer > shows no thumbnails or arrows for a single image | done | unit |
| ImageViewer > steps through the message's images with the arrows, keys and thumbnails | done | unit |
| ImageViewer > includes images still decrypting, and shows them once ready | done | unit |
| Holding a finger still on the image this long opens its menu (ImageMenu). | n/a (phone) | line 38 |
| Past the first/last image, a swipe only follows the finger this much. | done | line 43 |
| Sideways offset of an unzoomed image while it's being swiped. | done | line 65 |
| Animate button/keyboard/double-click zooms and swipes snapping back, but not drags and pinches. | done | line 67 |
| Track the stage's size (window resizes, phone rotation). | done | line 87 |
| React's wheel listener is passive, so it can't stop the page from scrolling. | done | line 118 |
| A finger held still on the image: its menu (and this touch does nothing else). | n/a (phone) | line 167 |
| The tap's click comes after the viewer has gone: it mustn't open the picture behind. | done | line 259 |
| Full-screen view of a message's images: zoom (wheel, pinch, double click/tap, buttons, + - 0 keys), pan (drag), step through them (arrows, ← → keys, swipe, thumbnails), save, open… | done | line 333 |
| The image's menu (right-click, or hold on a phone): { anchor }. | done | line 341 |
| Opening it in a new tab (in the desktop app: the web app at the picture, when it's in a chat). | done | line 350 |
| Keys go to the viewer only: stopped at the window's capture phase, before the composer's Escape-cancels-reply and other listeners see them. | done | line 361 |
| The image's menu has the keys while it's open (Escape closes it, not the viewer). | done | line 365 |
| Focus moves into the viewer (so typing doesn't go to the message box) and back after. | done | line 386 |

### `components/ImageViewerProvider.jsx`

**done** · 47 lines · Holds the one open image viewer: 'openImage({ images, index })' shows 'images[index]' of a message's images (gallery items, see utils/imageGallery.js).

Needs: `contexts.js`, `utils/overlayHistory.js`, `components/ImageViewer.jsx`

Native: what lies over the page is held by `native/app/src/frame.rs` (`Over`); going back closes it. `node native/compare/viewer.mjs`.

Verify: no test of its own; through `src/App.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `popstate` on window |  | done | by hand |

### `services/epub/sanitize.js`

**done** · 208 lines · What of a book's pages may reach the app (docs/uploads.md, EPUB reader).

Needs: `services/epub/epubPackage.js`

Native: nothing is cleaned: `client/src/book/chapter.rs` makes text, tables and pictures of a page, and knows no scripts, frames, forms or addresses to fetch. A drawing's own pictures come from the book only (`app/src/epub/pictures.rs`)

Verify: `npx vitest run src/services/epub/sanitize.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| sanitising a book > runs nothing: scripts, handlers, javascript: and data: links, frames, forms, refreshes | done | unit |
| sanitising a book > loads nothing from other sites: pictures, CSS, fonts, SVG paints | done | unit |
| sanitising a book > keeps links to other sites as links that open elsewhere, and links inside the book as jumps | done | unit |
| sanitising a book > puts an SVG picture inline, sanitised, never as an SVG file | done | unit |
| sanitising a book > cleans CSS: url()s resolved in the book, everything that fetches blocked | done | unit |
| URL-bearing and behaviour attributes the rewrite below doesn't handle: removed. | done | line 39 |
| CSS escapes written out ('\75 rl(' is 'url('), so what's checked below is what a browser would read. | done | line 59 |
| Functions that fetch from a string or a url() written in a way the pattern above doesn't take: made invalid, so the browser drops the declaration. | done | line 75 |
| No other files (@import), no fonts (a shadow root doesn't use them anyway). | done | line 83 |
| Each one stands in as a mark (NULs can't be in 'css' any more) while what's left is checked, so it isn't taken for one of the book's own url()s. | done | line 96 |
| Rewrites every address in 'root' (DOMPurify's output, still outside the page) as the comment at the top says. | done | line 115 |
| &lt;use>, gradients...: only the SVG's own parts | done | line 143 |
| An &lt;img>: the book's PNG, JPEG, GIF or WebP as a blob URL, its SVG put inline in its place (not inside another SVG file), anything else nothing but its alt text. | done | line 172 |

### `services/epub/epubBook.js`

**done** · 109 lines · A book as the reader (EpubReader) shows it: its chapters one at a time, each sanitised (sanitize.js) with its pictures as blob URLs made from the book's own files, released when the book is closed.

Needs: `services/epub/epubPackage.js`, `services/epub/imageType.js`, `services/epub/sanitize.js`

Native: `client/src/book`; `vectors/books.mjs`

Verify: `npx vitest run src/services/epub/epubBook.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| EPUB books > reads an EPUB 3: title, author, chapters and contents | done | unit |
| EPUB books > reads an EPUB 2 NCX for contents | done | unit |
| EPUB books > links chapters to each other, and stylesheets and pictures to the book’s own files | done | unit |
| EPUB books > never makes a blob of a file whose bytes aren’t a picture, whatever the manifest says | done | unit |
| EPUB books > refuses what isn’t a book | done | unit |
| EPUB books > finds a cover three ways | done | unit |
| Opens 'blob' (the decrypted attachment) -> { title, author, chapterCount, contents ([{ label, index, fragment, children }], index -1 when it isn't a chapter), chapter(i), close()… | done | line 13 |

### `utils/epubPosition.js`

**done** · 44 lines · Where each book was left, on this device only (localStorage 'epubPosition:&lt;key>', the key being the attachment's file name in the store, utils/readerPosition.js): { index (chapter), fraction (how far down it) }.

Native: `client/src/reading.rs`, sealed with the account's key and gone when they log out, not rounded; the text's size is `book_text` in `settings.json`; `compare/book.mjs`

Verify: no test of its own; through `src/components/EpubReader.test.jsx`; on screen through `node e2e/epubreader.mjs`

### `components/EpubReader.jsx`

**done** · 359 lines · Laid over the book's own CSS inside each chapter's shadow root: the app's theme colours (a book's black text would vanish on a dark theme), pictures that fit, long words that wrap.

Needs: `i18n/index.js`, `components/Icon.jsx`, `components/ErrorState.jsx`, `services/epub/sanitize.js`, `services/epub/epubBook.js`, `utils/epubPosition.js`

Native: `app/src/epub` (`reader.rs`, `page.rs`, `laying.rs`, `table.rs`, `pictures.rs`), with what it shares with the PDF reader in `app/src/reader.rs`; `compare/book.mjs`. What isn't laid out as Chrome does is in NATIVE.md's log

Verify: `npx vitest run src/components/EpubReader.test.jsx`; `node e2e/epubreader.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Chapter {{number}} of {{total}}” | 37 | done | by hand |
| click | button “Close the book” | 294 | done | by hand |
| click | button “Smaller text” | 303 | done | epubreader.mjs |
| click | button “Bigger text” | 306 | done | epubreader.mjs |
| click | button “Contents” | 310 | done | unit |
| click | button “Previous chapter” | 333 | done | epubreader.mjs |
| click | button “Next chapter” | 337 | done | unit |
| click | button “Close contents” | 347 | done | by hand |
| listens | `wheel` on scroller |  | done | by hand |
| listens | `touchstart` on scroller |  | n/a (phone) | by hand |
| listens | `keydown` on scroller |  | done | by hand |
| listens | `load` on img |  | done | by hand |
| listens | `scroll` on scroller |  | done | by hand |
| listens | `click` on host |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| EpubReader > opens a book at its first chapter, follows its links and its contents, and closes with Escape | done | unit |
| EpubReader > reopens a book where it was left | done | unit |
| EpubReader > says when a book can't be opened, and when it couldn't be downloaded | done | unit |
| The full-screen reader of an EPUB book (docs/uploads.md, EPUB reader), opened by ReaderProvider. | done | line 55 |
| Where to go once the chapter being loaded is drawn: { fragment } or { fraction }. | done | line 71 |
| Draws the chapter into the shadow root (a copy of its nodes, so drawing again is the same). | done | line 125 |
| Pictures change the height as they load: keep the place until the reader scrolls. | done | line 154 |
| Remembers the place, a moment after scrolling stops. | done | line 167 |
| Links in the book: another chapter (or a place in this one) is gone to here; another site's opens in the browser (target \_blank, sanitize.js); nothing else does anything. | done | line 202 |
| Keys go to the reader only (stopped at the window's capture phase, as the image viewer's): Escape closes the contents or the book, ← → change chapter, the rest scroll. | done | line 234 |
| Focus moves into the reader (so typing doesn't go to the message box) and back after. | done | line 264 |
| A book that downloaded but can't be read (broken, copy-protected, not an EPUB) says so; a download that failed says why. | done | line 274 |

### `utils/pdfPosition.js`

**done** · 57 lines · Where each PDF was left, on this device only (localStorage 'pdfPosition:&lt;key>', the key being the attachment's file name in the store, utils/readerPosition.js): { page (from 1), fraction (how far down that page) }.

Native: `client/src/reading.rs`, sealed with the account's key and gone when they log out; the zoom is `pdf_zoom` in `settings.json`; `compare/reading.mjs`

Verify: `npx vitest run src/utils/pdfPosition.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| pdfPosition > keeps where each PDF was left, on this device | done | unit |
| pdfPosition > remembers nothing without a key, and ignores nonsense | done | unit |
| pdfPosition > keeps the device's zoom: automatic, fit width, fit page or a scale within bounds | done | unit |

### `components/PdfReader.jsx`

**done** · 599 lines · What Find's state numbers mean (PDF.js's FindState).

Needs: `i18n/index.js`, `utils/saveFile.js`, `services/pdf/pdfjs.js`, `components/Icon.jsx`, `components/ErrorState.jsx`, `services/pdf/pdfjsData.js`, `utils/pdfPosition.js`

Native: `app/src/pdf/reader.rs` (with `bars.rs`, `over.rs`, `finding.rs`), on `native/pdf`; `compare/reading.mjs`, `compare/pdf.mjs`. A page that can't be drawn has a sign on it.

Verify: `npx vitest run src/components/PdfReader.test.jsx`; `node e2e/pdfreader.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “—” | 36 | done | by hand |
| submit | form `.pdf-reader-password` | 56 | done | by hand |
| change | password “Password” | 65 | done | unit |
| click | button “Cancel” | 78 | done | unit |
| click | button “Close the PDF” | 462 | done | by hand |
| submit | form `.pdf-reader-page` | 470 | done | pdfreader.mjs |
| change, blur | text “Page number, of {{total}}” | 479 | done | by hand |
| click | button “Zoom out” | 491 | done | pdfreader.mjs |
| change | select “Zoom” | 494 | done | pdfreader.mjs |
| click | button “Zoom in” | 509 | done | pdfreader.mjs |
| click | button “Find in PDF” | 513 | done | unit |
| click | button “Contents” | 524 | done | unit |
| click | button “Download {{name}}” | 535 | done | by hand |
| submit | form `.pdf-reader-find` | 542 | done | pdfreader.mjs |
| change, keydown | search “Find in PDF” | 550 | done | unit |
| click | button “Previous match” | 566 | done | by hand |
| click | button “Close find” | 572 | done | by hand |
| click | button “Close contents” | 587 | done | by hand |
| key | `Escape` |  | done | by hand |
| key | `f` |  | done | by hand |
| key | `F` |  | done | by hand |
| key | `+` |  | done | by hand |
| key | `=` |  | done | by hand |
| key | `-` |  | done | by hand |
| key | `0` |  | done | by hand |
| key | `Enter` |  | done | by hand |
| listens | `scroll` on container |  | done | by hand |
| listens | `click` on container |  | done | unit |
| listens | `wheel` on container |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| PdfReader > shows the pages with the page number, zoom, Find and Contents | done | unit |
| PdfReader > goes back to where the PDF was left, and remembers the place when closed | done | unit |
| PdfReader > asks for a password, says when it was wrong, and never keeps it | done | unit |
| PdfReader > closes when the password is cancelled | done | unit |
| PdfReader > says when a file isn't a PDF it can open, and when the download failed | done | unit |
| PdfReader > lets only another site's http(s) and mailto links out of a PDF | done | unit |
| The only addresses a PDF's links may go to, opened in the browser (target \_blank, PDF.js's link service). | done | line 22 |
| Asks for a PDF's password (held in this component only while the prompt is up, then handed to PDF.js; never saved). | done | line 47 |
| The full-screen reader of a PDF (docs/uploads.md, PDF reader), opened by ReaderProvider. | done | line 85 |
| Downloads and opens the PDF (asking for its password if it has one). | done | line 110 |
| the rest of PDF.js's data files, for reading offline later | n/a (browser) | line 139 |
| No downloadManager (files attached inside a PDF are never opened) and no scripting manager (its JavaScript never runs); forms are drawn but can't be filled in. | done | line 176 |
| Remembers the place, a moment after scrolling stops (and on closing): the page at the top and how far down it. | done | line 227 |
| Ctrl/⌘ + the wheel (and a trackpad's pinch) zooms the pages, not the whole app. | done | line 281 |
| Keys go to the reader only (stopped at the window's capture phase, as the image viewer's): Escape closes Find, the contents or the PDF; ← → Page Up/Down move by a page, Home/End… | done | line 370 |
| Focus moves into the reader (so typing doesn't go to the message box) and back after. | done | line 412 |

### `components/ReaderProvider.jsx`

**done** · 61 lines · The readers and everything they need (a book's parser and DOMPurify; PDF.js) load only when the first book or PDF is opened.

Needs: `contexts.js`, `utils/overlayHistory.js`, `components/EpubReader.jsx`, `components/PdfReader.jsx`

Native: `pdf::reader::open` and `epub::reader::open`, as an `Over` (`app/src/frame.rs`), which going back closes

Verify: no test of its own; through `src/App.test.jsx`; on screen through `node e2e/logoutoffline.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `popstate` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Holds the one open book or PDF (EPUB reader and PDF reader in docs/uploads.md): 'openReader({ kind: 'epub' \| 'pdf', name, load, positionKey })'. | done | line 12 |

## Phase 8: Messages, the editor and the chat pane

The message box, the message list, reactions, polls, forwards, pins, search: shared by every kind of chat. Needs phases 1, 2, 3, 4, 5, 7.

### `services/shareService.js`

**missing** · 84 lines · What another app shared to Voicaw (the Android app's 'share' event, Share.java), waiting for the share screen (components/ShareDialog.jsx): { files: [{ uri, name, type, size }], text, skipped }.

Needs: `i18n/index.js`, `utils/android.js`, `utils/api.js`, `services/chunkedAttachment.js`, `utils/attachmentMarkup.js`, `services/attachmentUpload.js`, `utils/mediaDimensions.js`

Verify: no test of its own; through `src/components/ShareDialog.test.jsx`, `src/services/logout.test.js`; on screen through `node e2e/share.mjs`, `node e2e/forward.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Reads the shared files from the phone (only now: they were shared as content:// addresses), encrypts and uploads each once, and returns their markup for a message, '![name](url)'… | missing | line 35 |
| One at a time: a phone holds one file's worth of work, not ten. | missing | line 59 |

### `hooks/useGroupPicture.js`

**done** · 20 lines · The blob URL of a group's picture ('picture': { id, key } from its name record), or null while it loads, when it has none or when it can't be read.

Needs: `services/groupPictures.js`

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`; on screen through `node e2e/groupcard.mjs`, `node e2e/grouppictures.mjs`

### `components/group/GroupPicture.jsx`

**done** · 10 lines · A group DM's picture ('picture' from its name record, see useGroupList), or 'children' (the members' pictures, say) when it has none or it hasn't loaded.

Needs: `hooks/useGroupPicture.js`

Verify: no test of its own; through `src/components/DmSidebar.test.jsx`, `src/components/ShareDialog.test.jsx`; on screen through `node e2e/notes.mjs`, `node e2e/friends.mjs`

### `components/guild/InviteEmbed.jsx`

**missing** · 101 lines · The card under a message with an invite link: the guild's picture and name, and Join Guild (or Go to Guild when you're already in it).

Needs: `contexts.js`, `i18n/index.js`, `utils/privacy.js`, `utils/guildDisplay.js`, `components/guild/GuildIcon.jsx`, `services/guildService.js`

Verify: `npx vitest run src/components/guild/InviteEmbed.test.jsx`; `node e2e/invites.mjs`, `node e2e/vanity.mjs`, `node e2e/guildfolders.mjs`, `node e2e/previewprivacy.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Show” | 67 | missing | unit |
| click | button “Go to Guild” | 81 | missing | unit |
| click | button “Join Guild” | 83 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| invite embeds > shows the guild with Join Guild, and joins | missing | unit |
| invite embeds > offers Go to Guild to members | missing | unit |
| invite embeds > loads at once in encrypted chats by default | missing | unit |
| with Settings → Privacy turned off > asks the server only once tapped in encrypted chats | missing | unit |
| with Settings → Privacy turned off > loads waiting cards as soon as it is turned back on | missing | unit |
| with Settings → Privacy turned off > embeds each invite once and ignores other sites | missing | unit |
| with Settings → Privacy turned off > says when an invite is invalid | missing | unit |
| event embeds > shows the event in encrypted chats too, and View opens it | missing | unit |
| event embeds > takes an RSVP from the card | missing | unit |
| event embeds > asks the server only once tapped with Settings → Privacy turned off | missing | unit |

### `services/interactionService.js`

**done** · 72 lines · Bots' commands and components (server/routes/interactions.js, docs/bots.md).

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/BotModal.test.jsx`, `src/components/CommandComposer.test.jsx`; on screen through `node e2e/components.mjs`

Native: `client/src/commands.rs`, `client/src/bots.rs`. `node native/compare/commands.mjs`.

### `components/MessageComponents.jsx`

**done** · 212 lines · (Not a React hook despite its name.)

Needs: `contexts.js`, `i18n/index.js`, `utils/botComponents.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/MessageReactions.jsx`, `services/interactionService.js`

Native: `client/src/bots.rs`, `app/src/messages/parts.rs`. `node native/compare/buttons.mjs`.

Verify: `npx vitest run src/components/MessageComponents.test.jsx`; `node e2e/components.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.bot-button` | 54 | done | unit |
| click | button `.bot-select-field` | 105 | done | components.mjs |
| click | button `.bot-select-option` | 124 | done | components.mjs |
| click | button “Done” | 138 | done | unit |
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `keydown` on document |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageComponents > draws buttons in their styles; a click asks the bot | done | unit |
| MessageComponents > opens a link button in a new tab without telling the site where from, and never asks the bot | done | unit |
| MessageComponents > says the interaction failed, or that the bot did not respond, for a few seconds | done | unit |
| MessageComponents > sends a string select choice straight away | done | unit |
| MessageComponents > lets several be ticked, within the limits, then sends them with Done | done | unit |
| MessageComponents > lists the guild for user, role and channel selects | done | unit |
| A bot's buttons and select menus under its message (Discord's action rows; server/components.js). | done | line 15 |
| A select menu: a field showing the choice (or the placeholder) that opens the list. | done | line 60 |
| Once sent, the select shows its defaults again (as in Discord); the bot's answer, if it changes the message, is what stays. | done | line 86 |

### `components/InteractionNotes.jsx`

**partial** · 69 lines · What a bot's interaction replies carry (server/interactions.js): the "&lt;person> used /command" line above a command's answer, "&lt;bot> is thinking…" while a reply is deferred, and the "Only you can see this" footer of an ephemeral message.

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/botComponents.js`, `components/Avatar.jsx`, `components/ImportedMessage.jsx`, `services/interactionService.js`

Native: `client/src/bots.rs`, `app/src/messages/{row,snippet}.rs`. `node native/compare/buttons.mjs`.

Verify: `npx vitest run src/components/InteractionNotes.test.jsx`; `node e2e/components.mjs`, `node e2e/replyavatar.mjs`, `node e2e/avatar.mjs`, `node e2e/history-import.mjs` (and 6 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Dismiss message” | 55 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| interaction replies in the message list > says who used which command above the answer, and never joins it to the message before | done | unit |
| interaction replies in the message list > shows "&lt;bot> is thinking…" for a deferred reply | done | unit |
| interaction replies in the message list > marks an ephemeral reply as only yours, with no reactions or menu, and Dismiss removes it | done | unit |
| Above a command's answer (message.interaction with a name): who used which command. | partial | line 14 |
| A deferred reply before the bot fills it in. | done | line 39 |
| Under an ephemeral message: only you see it (until you reload), and Dismiss hides it now. | done | line 49 |

### `components/PollVoters.jsx`

**partial** · 59 lines · Who voted for each answer of a poll: a tab per answer (its emoji, text and count), starting on 'initialOption', and the list of voters for the chosen one.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `components/MessageReactions.jsx`

Native: `app/src/messages/voters.rs`. `node native/compare/polling.mjs`.

Verify: `node e2e/polls.mjs`, `node e2e/hiddenpolls.mjs`; no test of its own; through `src/components/Poll.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “( )” | 22 | partial | by hand |

### `components/Poll.jsx`

**partial** · 340 lines · The current time (unix s), redrawn every minute until 'endsAt' and once right at it.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/pollMarkup.js`, `components/guild/ConfirmDialog.jsx`, `components/MessageReactions.jsx`, `components/PollVoters.jsx`

Native: `app/src/messages/poll.rs`. `node native/compare/polling.mjs`. Not yet: votes that the server holds back (guilds).

Verify: `npx vitest run src/components/Poll.test.jsx`; `node e2e/openpolls.mjs`, `node e2e/hiddenpolls.mjs`, `node e2e/polls.mjs`, `node e2e/longpolls.mjs` (and 3 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Remove the answer {{answer}}” | 172 | partial | by hand |
| click | button “✓” | 199 | partial | by hand |
| click | button “{{answer}}: {{count}} votes, your vote. Show who voted / {{answer}}: {{count}} votes. Show who voted” | 231 | partial | by hand |
| submit, click, keydown | form `.poll-add-answer` | 250 | partial | openpolls.mjs |
| change | input “Add an answer” | 251 | partial | by hand |
| click | button “End poll” | 275 | partial | openpolls.mjs |
| click | button “Show results” | 278 | partial | unit |
| click | button “Remove vote” | 281 | partial | unit |
| click | button “Back to vote” | 284 | partial | polls.mjs |
| click | button “Vote” | 289 | partial | unit |
| touchstart, contextmenu, click | span | 300 | missing | by hand |
| touchstart, contextmenu, click | span | 312 | missing | by hand |
| touchstart, contextmenu, click | span | 326 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| a poll with hidden results > shows its author only how many voted, with no way to the results | partial | unit |
| a poll with hidden results > marks your own vote once you voted, and nothing about the others | partial | unit |
| a poll with hidden results > shows the results once it has closed | partial | unit |
| a poll with hidden results > asks the server for the votes when it closes, again until they come, not showing wrong results | done | unit |
| Calls 'reveal' (async, whether it's done) once 'waiting', and again ever less often until it is (this device's clock may be ahead of the server's, or the connection gone). | missing | line 39 |
| A poll message (utils/pollMarkup.js), in two phases like Discord's: - voting: tapping answers only selects them (one, or several in a multiple-choice poll); Vote sends the choice,… | partial | line 63 |
| Your own vote can be here before the server's count has it. | missing | line 100 |
| The answer being typed in (an open poll), and why it can't be added. | partial | line 108 |
| Only while voting, like adding: not on the results (Remove vote first). | partial | line 117 |
| Already reported (the composer's error line); the choice stays for another try. | partial | line 144 |
| Not ticked (it would look voted for): it's picked like any other answer. | partial | line 157 |
| not the message's own click handling | partial | line 168 |
| It's portalled out of the message, but React still passes its events up to the message: a long press in it mustn't open the message's actions. | missing | line 324 |

### `components/PollEndNotice.jsx`

**partial** · 78 lines · "&lt;answer> won with 60% (3 of 5 votes).", a plural (chat.pollEnd.won\_one / \_other).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/pollMarkup.js`, `components/Icon.jsx`, `components/MessageReactions.jsx`

Verify: `node e2e/pollendreplies.mjs`, `node e2e/hiddenpolls.mjs`, `node e2e/polls.mjs`; no test of its own; through `src/components/MessageList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “View poll” | 71 | partial | polls.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| A "poll ended" row (server pollTimers.js): whose poll closed, and its result: the winning answer and its share of the voters, a draw, or nobody voted. | partial | line 34 |

### `components/PinNotice.jsx`

**done** · 41 lines · A "pinned a message" row (server pins.js, system 'pin'), as Discord's: who pinned which message.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`

Native: `app/src/messages/notice.rs`. `node native/compare/pins.mjs`.

Verify: `npx vitest run src/components/PinNotice.test.jsx`; `node e2e/pins.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.pin-notice-link` | 25 | done | by hand |
| click | button “See all pinned messages.” | 31 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| PinNotice > says who pinned a message, jumps to it and opens the pinned list | done | unit |
| PinNotice > has no buttons where there is nothing to open | done | unit |

### `utils/callLog.js`

**partial** · 46 lines · Calls in the chat history (server callLog.js): a row with 'system' 'call' whose content is plaintext '{ v: 1, outcome: 'ended' \| 'missed' \| 'declined', duration (s), joined: [ids] }', written by the server (so it's only ever shown as a notice, never as someone's message).

Needs: `i18n/index.js`

Verify: `npx vitest run src/utils/callLog.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| call log > reads only call rows it understands | partial | unit |
| call log > says how long a call lasted | partial | unit |
| call log > tells everyone the same about an answered call, and the caller apart when nobody picked up | partial | unit |

### `components/CallLogNotice.jsx`

**partial** · 29 lines · A call in a DM or group's history (utils/callLog.js): how long it lasted, or that it was missed, as seen by 'meId'.

Needs: `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/callLog.js`

Verify: `node e2e/calllog.mjs`; no test of its own; through `src/components/MessageList.test.jsx`

### `components/guild/ThreadSummary.jsx`

**done** · 54 lines · Under a message a thread started from ('thread', server threads.js): its name, how many messages it has and when it was last active (or that it's archived).

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`

Native: `app/src/threads/summary.rs`, and the row of one that was started by itself in `app/src/messages/notice.rs`. `node native/compare/threads.mjs`.

Verify: `node e2e/threads.mjs`, `node e2e/account.mjs`, `node e2e/dmrail.mjs`, `node e2e/groupnames.mjs` (and 3 more scripts that touch it); no test of its own; through `src/components/MessageList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “No messages yet / {{count}} messages Archived” | 17 | done | threads.mjs |
| click | button “See all threads” | 48 | done | threads.mjs |

### `components/guild/JoinLogNotice.jsx`

**missing** · 40 lines · A join log row (server/joinLog.js, system 'member\_join' / 'member\_leave'): who joined or left the guild, and when.

Needs: `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`

Verify: `npx vitest run src/components/guild/JoinLogNotice.test.jsx`; `node e2e/joinlog.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, keydown | strong `.join-log-name` | 23 | missing | joinlog.mjs |
| key | `Enter` |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| JoinLogNotice > says who joined or left, and their name opens their profile card | missing | unit |

### `editor/messageDoc.js`

**partial** · 269 lines · What the message editor holds, and its conversion to and from message text (the markdown the rest of the app sends and stores).

Native: `native/client/src/editor/content.rs` and `words.rs`, tested against `native/vectors/editor.mjs`; drawn by `native/app/src/message_box.rs` (`compare/texts.mjs`), not in the app yet.

Needs: `utils/attachmentMarkup.js`, `emoji/customEmoji.js`, `utils/timestamps.js`

Verify: `npx vitest run src/editor/messageDoc.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| messageDoc > round-trips message text, lines included | done | unit |
| messageDoc > turns attachment placeholders into chips and back | done | unit |
| messageDoc > turns a sent message's attachments into chips, keeping their links exactly | done | unit |
| messageDoc > turns custom emoji into images when their URL is known | done | unit |
| messageDoc > copies a selection as message text, objects included | done | unit |
| messageDoc > gives the current line up to the cursor, with objects as one character | done | unit |
| messageDoc mentions > turns mentions of known people into @name nodes and back | done | unit |
| messageDoc mentions > turns role mentions into nodes with their colour, and back | done | unit |
| messageDoc mentions > turns channel mentions of known channels into #name nodes and back | done | unit |
| deleteWord > deletes the word before the cursor and not a chip in front of it | done | unit |
| deleteWord > takes a chip only when no text is between it and the cursor | done | unit |
| deleteWord > stops at punctuation and leaves line starts to the base keymap | done | unit |
| deleteWord > deletes forwards the same way | done | unit |
| A copied part of the document as message text, for the clipboard: custom emoji, mentions and the rest stay what they are when pasted back (left to themselves they'd copy as… | missing | line 146 |
| Message text -> editor document. 'resolveCustomEmoji(id, name)' gives a custom emoji's image URL (by default its place in the object store); without one, '&lt;:name:id>' stays as… | missing | line 167 |
| Ctrl+Backspace / Ctrl+Delete (Alt on macOS): deletes the word beside the cursor and nothing more. | missing | line 232 |

### `editor/markdownPreview.js`

**partial** · 166 lines · Markdown as you type (like Discord's message box): the text stays exactly as typed, markers included, but is shown the way the message will look: \*\*bold\*\*, \_\_underline\_\_, \*italic\* (also \_italic\_), ~~strikethrough~~, \|\|spoilers\|\|, 'code', ''' code blocks ''' and > quotes (like Discord, # headings aren't previewed, though messages show them).

Native: `native/client/src/editor/preview.rs`, the same on every sample; drawn by `native/app/src/message_box.rs` (`compare/texts.mjs`), not in the app yet.

Verify: `npx vitest run src/editor/markdownPreview.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| markdownPreview > shows bold and italic, keeping the markers (dimmed) | done | unit |
| markdownPreview > shows spoilers, spaces inside allowed, with formatting inside | done | unit |
| markdownPreview > nests: \*\*\*both\*\*\*, and bold inside italic | done | unit |
| markdownPreview > leaves what wouldn't be formatted alone | done | unit |
| markdownPreview > shows code, with nothing formatted inside it | done | unit |
| markdownPreview > respects backslash escapes | done | unit |
| markdownPreview > marks quotes and code blocks as whole lines, but not headings (like Discord) | done | unit |
| markdownPreview > sees ''' on one line as a whole block, opening nothing | done | unit |
| markdownPreview > closes a code block at ''' ending a line | done | unit |
| markdownPreview > keeps an unfinished code block open to the end | done | unit |
| Emphasis-like markers, longest first so \*\* is tried before \*. | missing | line 62 |
| If an inline code span starts at 'i' (a run of backticks), the index just past its closing run; else -1. | missing | line 106 |

### `editor/editorRegistry.js`

**missing** · 12 lines · Message editors by their editable element, so tests can drive them (a contenteditable can't be typed into from jsdom).

Verify: no test of its own; through `src/editor/MessageEditor.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

### `editor/MessageEditor.jsx`

**partial** · 421 lines · Deleting a word: Ctrl on Windows, Linux and Android, Alt (Option) on macOS and iOS.

Needs: `contexts.js`, `utils/locale.js`, `utils/timestamps.js`, `editor/messageDoc.js`, `editor/markdownPreview.js`, `editor/editorRegistry.js`, `spellcheck/spellcheckPlugin.js`, `services/linkRules.js`

Verify: `npx vitest run src/editor/MessageEditor.test.jsx`

Native: `app/src/message_box/`, checked against today's box by `native/compare/box.mjs` (keys, mouse, clipboard) and `native/compare/ime.mjs` (input methods), looks by `native/compare/texts.mjs`. Not there: completing, its name for screen readers, attachments, pasted files, cleaning links (it's given the cleaned text), counting times.

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageEditor > is a labelled textbox showing its placeholder while empty | partial | unit |
| MessageEditor > completes a custom emoji, and shows &lt;:name:id> from text as its image | done | unit |
| MessageEditor > shows timestamps as they will read, typed, pasted as text or inserted | missing | unit |
| MessageEditor > keeps a relative timestamp counting | missing | unit |
| MessageEditor > completes a mention, and shows &lt;@id> of people it knows as @name | done | unit |
| MessageEditor > shows markdown as it will look, keeping the text exactly as typed | done | unit |
| MessageEditor > reports text and the line up to the cursor | missing | unit |
| MessageEditor > sends on Enter when asked to, and makes a new line with Shift+Enter | done | unit |
| MessageEditor > makes a new line on Enter otherwise (mobile) | missing | unit |
| MessageEditor > lets onKeyDown take a key first | missing | unit |
| MessageEditor > holds attachments as chips, and removes them by id | missing | unit |
| MessageEditor > shows custom emoji as images | done | unit |
| MessageEditor > refuses edits past maxLength, but not attachments | partial | unit |
| MessageEditor > pastes files to onPasteFiles and everything else as plain text | partial | unit |
| MessageEditor > takes tracking out of pasted links when asked to, and undo puts it back | missing | unit |
| MessageEditor > takes tracking out of a link a keyboard puts in whole (no paste event), as its own undo step | missing | unit |
| MessageEditor > copies custom emoji and mentions as message text, so pasting gives them back | done | unit |
| MessageEditor > sets and clears its text | done | unit |
| The message box: a small ProseMirror editor whose value is message text (see messageDoc), with draft attachments as chips, custom emoji as images and mentions as '@name' inline. | partial | line 23 |
| A keyboard's link waiting to be cleaned (handleTextInput): swapped only if the text is still where it went in. | missing | line 169 |
| Links without their tracking (Settings → Privacy, off by default): swapped in as an undo step of its own, so Ctrl+Z gives the link back as it was pasted. | missing | line 220 |
| Text a keyboard puts in whole (Android keyboards' clipboard suggestion, which fires no paste event; also a word committed at once): links in it lose their tracking too, as its own… | missing | line 231 |
| After ProseMirror has read the composition's last change. | missing | line 251 |
| Mid-composition (IME, some phone keyboards): the text isn't final yet. | done | line 311 |
| Replaces the 'count' characters before the cursor (a ":blob" or ":blob:" being completed) with a custom emoji ({ id, name, url }) and a space. | done | line 340 |
| Replaces the 'count' characters before the cursor (an "@na" being completed) with a mention ({ id, name }) and a space. | done | line 350 |
| Replaces the 'count' characters before the cursor (an "@time tomorrow 8pm") with a timestamp ({ unix, style }) and a space. | partial | line 385 |
| Replaces the 'count' characters before the cursor (e.g. a ":smi" being completed). | partial | line 395 |

### `components/MentionSuggestions.jsx`

**partial** · 94 lines · One "@time" format: the time as it will read (a relative one counting), and the format's name.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/guild/ChannelIcon.jsx`, `utils/timestamps.js`

Native: `app/src/suggestions.rs`. `node native/compare/suggesting.mjs`.

Native: `client/src/guilds/named.rs`, `client/src/suggestions.rs`, `app/src/suggestions.rs`; checked by `native/compare/mentions.mjs`.

Verify: `node e2e/timeshortcut.mjs`, `node e2e/channel-mentions.mjs`, `node e2e/colours.mjs`, `node e2e/emojicopy.mjs` (and 4 more scripts that touch it); no test of its own; through `src/components/Composer.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, mouseenter | div `.emoji-suggestion` | 50 | partial | timeshortcut.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| The "@name" autocomplete list shown above the composer, like EmojiSuggestions (and styled the same): 'items' from searchMentions (utils/mentions): people, roles (in their colour),… | done | line 23 |
| mousedown (not click) so the message box keeps focus. | partial | line 54 |

### `components/EditorSuggestions.jsx`

**partial** · 19 lines · The list for what's being typed in a message editor: 'suggest' from useEditorSuggestions.

Needs: `components/EmojiSuggestions.jsx`, `components/MentionSuggestions.jsx`

Native: `app/src/suggestions.rs`. `node native/compare/suggesting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

### `hooks/useEditorSuggestions.js`

**partial** · 124 lines · "@", "@na": a mention being typed (not "a@b").

Needs: `emoji/emojiContext.js`, `emoji/customEmojiContext.js`, `emoji/emojiAutocomplete.js`, `utils/mentions.js`, `utils/timePhrase.js`

Native: `app/src/suggestions.rs`. `node native/compare/suggesting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `ArrowDown` |  | partial | by hand |
| key | `ArrowUp` |  | partial | by hand |
| key | `Enter` |  | partial | by hand |
| key | `Tab` |  | partial | by hand |
| key | `Escape` |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| "#", "#gen": a channel being typed (not "a#b"). | partial | line 17 |
| The suggestions of a message editor (EditorSuggestions draws them), for the message box (Composer, which adds bot commands) and editing a message in place (InlineMessageEdit):… | partial | line 20 |
| Only one kind can match what's before the cursor. | partial | line 39 |
| "@time": a timestamp (now, or the time the words after it say), and for "@time" alone the people whose names start with it after the formats (someone called "time" stays… | partial | line 53 |
| Read again, so "now" and "in 2 hours" are from the moment it's picked. | partial | line 77 |
| True when the key moved through, picked or closed the suggestions. | partial | line 104 |

### `components/InlineMessageEdit.jsx`

**partial** · 69 lines · A message being edited in place (MessageList), with the message box's ":smi", "@na" and "#gen" suggestions ('suggestFrom': useEditorSuggestions' people, roles, roleInfo, canMentionEveryone and channels) above it (in the row, not floating: the list scrolls, so the top message's would be cut off).

Needs: `i18n/index.js`, `editor/MessageEditor.jsx`, `components/EditorSuggestions.jsx`, `hooks/useEditorSuggestions.js`

Native: `app/src/messages/edit.rs`. `node native/compare/acting.mjs`, `node native/compare/suggesting.mjs`.

Verify: `node e2e/edithistory.mjs`, `node e2e/mentions.mjs`; no test of its own; through `src/components/MessageList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | a | 60 | partial | by hand |
| click | a | 61 | partial | by hand |
| key | `Escape` |  | partial | by hand |

### `utils/rehypeMentions.js`

**missing** · 57 lines · Rehype plugin (for react-markdown): marks mentions in message text so MessageList can draw them with current names (the plugin needn't know names, and stays the same object): '&lt;@id>' → &lt;span class="mention" data-mention-id>, '&lt;@&id>' → &lt;span data-role-mention-id>, '&lt;#id>' → &lt;span data-channel-mention-id>, '@everyone' / '@here' → &lt;span data-mention-everyone> (drawn as a mention only if the message really pinged…

Needs: `utils/timestamps.js`

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A person, a role, @everyone/@here (not inside a word or an address), a channel, or a timestamp. | missing | line 12 |
| @everyone's match starts with the character before it, which stays text. | missing | line 37 |

### `utils/rehypeTightLists.js`

**missing** · 23 lines · Rehype plugin (for react-markdown): drops the newlines markdown leaves between a list's blocks.

Verify: `npx vitest run src/utils/rehypeTightLists.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| rehypeTightLists > drops the newlines around a nested list | missing | unit |
| rehypeTightLists > keeps line breaks inside an item and outside lists | missing | unit |

### `components/Timestamp.jsx`

**missing** · 18 lines · A timestamp in a message ('&lt;t:unix:style>', see utils/timestamps): the time in the reader's time zone and date format, a relative one ("in 8 hours") kept up to date, and the full date and time on hover, as in Discord.

Needs: `utils/dateFormat.js`, `utils/timestamps.js`

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

### `utils/rehypeHighlightShared.js`

**missing** · 13 lines · rehype-highlight, set up once. react-markdown builds its processor on every render, which runs each plugin's setup again, and rehype-highlight's registers some 40 highlight.js languages: a few ms each time, for every message, embed field and description drawn.

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

### `utils/messageMenuPlacement.js`

**partial** · 16 lines · The hover menu (quick reactions, edit, delete...) sits just above its message, over the end of the one before, so it never covers the message's own text.

Native: `app/src/messages/row.rs`, `tools.rs`. `node native/compare/acting.mjs`.

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`

### `utils/messageGroups.js`

**missing** · 36 lines · How long after someone's message another of theirs still joins it (like Discord).

Verify: `npx vitest run src/utils/messageGroups.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| continuesGroup > joins the same person's next message within 7 minutes | done | unit |
| continuesGroup > doesn't join someone else, a reply, the first row, system lines or across midnight | done | unit |
| continuesGroup > never groups a group DM message whose sender is not verified, or joins one | done | unit |
| continuesGroup > groups imported messages only by the same archive author, never with live ones | missing | unit |
| continuesGroup > groups a webhook's messages only with the same webhook, name and picture | missing | unit |
| startsNewDay > divides rows on different days, however close together | done | unit |
| startsNewDay > puts one above the first row only once there is no older history | done | unit |
| startsNewDay > counts a message still sending (no timestamp) as now | missing | unit |
| Whether 'msg' joins 'prev' (the row above) without its own avatar, name and time: the same sender, within GROUP\_WINDOW\_S, the same day, and not a reply. | missing | line 4 |
| Webhooks (no sender) group only with the same webhook, under the same name and picture. | missing | line 15 |
| Imported messages (history imports) group only with the same archive author (unlinked ones all have sender 0), never with live messages. | missing | line 18 |
| A row's time in ms; a message still sending has no timestamp yet: it's now. | missing | line 26 |
| Whether a day divider goes above 'msg' (like Discord's): it's on another day (on this device's calendar) than the row above. | missing | line 29 |

### `utils/editHistory.js`

**partial** · 10 lines · Whether a message has an edit history to show (EditHistoryDialog; Edit history in docs/messages.md): an edited, sent message from a person.

Needs: `utils/pollMarkup.js`

Native: `has_versions` in `app/src/messages/tools.rs`. `node native/compare/acting.mjs`.

Verify: no test of its own; through `src/components/MessageList.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

### `components/BlockedMessage.jsx`

**partial** · 27 lines · A message from someone you've blocked (utils/blocks.js), in a guild or group: collapsed until you choose to see it, as in Discord, so a conversation still makes sense around it.

Needs: `i18n/index.js`

Native: `hidden` in `app/src/messages/row.rs`. `node native/compare/direct.mjs`. Guilds and groups come later.

Verify: `node e2e/blockmenu.mjs`, `node e2e/moderation.mjs`; no test of its own; through `src/components/MessageList.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Hide” | 12 | done | by hand |
| click | button “Show” | 21 | done | blockmenu.mjs |

### `components/MessageList.jsx`

**partial** · 1340 lines · react-markdown's 'components' must keep a stable identity: a new function each render is a new component type to React, which remounts (and reloads) every attachment on any re-render.

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/privacy.js`, `utils/botComponents.js`, `utils/pollMarkup.js`, `utils/forwardMarkup.js`, `utils/attachmentMarkup.js`, `components/Icon.jsx`, `utils/guildDisplay.js` and 47 more

Verify: `npx vitest run src/components/MessageList.test.jsx`; `node e2e/history-import.mjs`, `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`, `node e2e/avatar.mjs` (and 93 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, keydown | span “Spoiler, select to reveal” | 85 | done | unit |
| click, keydown | span `.mention` | 120 | done | unit |
| error | img `.emoji` | 168 | missing | unit |
| click | a | 210 | missing | by hand |
| click | button “React with {{name}}” | 384 | missing | by hand |
| click | button “Show edit history” | 553 | missing | by hand |
| mouseenter, mouseleave, contextmenu, click | div `.each-dm-message-wrapper` | 575 | missing | unit |
| error | img `.reply-avatar` | 593 | missing | unit |
| click | span `.reply-preview` | 609 | missing | unit |
| mousedown, click | button “Add reaction” | 631 | missing | unit |
| click | button `.icon-button` | 642 | missing | forward.mjs |
| click | button `.icon-button` | 648 | missing | forward.mjs |
| click | button `.icon-button` | 653 | missing | forward.mjs |
| click | button `.icon-button` | 658 | missing | forward.mjs |
| click | button `.icon-button` | 663 | missing | forward.mjs |
| error | img `.message-avatar` | 700 | missing | unit |
| click | button “Retry” | 812 | missing | errors.mjs |
| click | button “Delete” | 813 | missing | unit |
| mouseenter, mouseleave, contextmenu, click | div `.each-dm-message-wrapper` | 874 | missing | unit |
| mousedown, click | button “Add reaction” | 887 | missing | unit |
| click | button `.icon-button` | 897 | missing | forward.mjs |
| scroll | div `.message-scroller` | 1304 | partial | unit |
| key | `Enter` |  | missing | unit |
| key | Space |  | missing | by hand |
| listens | `mousemove` on window |  | missing | by hand |
| listens | `mouseout` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageList > shows mentions by name and highlights messages that mention you | done | unit |
| MessageList > draws the "New" divider above the first unread message, starting a new group there | missing | unit |
| MessageList > draws one line with the date and "New" where a new day starts at the first unread message | missing | unit |
| MessageList > highlights the message being replied to until the reply is sent or cancelled | missing | unit |
| MessageList > shows calls in the chat as notices, not messages | missing | unit |
| MessageList > shows display names, and a name opens that person's profile card | done | unit |
| MessageList > groups someone's messages sent close together under one name | partial | unit |
| MessageList > compact: no pictures, a short time on the first line, the name on every line | partial | unit |
| MessageList > opens the edit history from "edited", except on bots' messages | missing | unit |
| MessageList > hides spoilers until clicked, and in reply previews | missing | unit |
| MessageList > draws role mentions in their colour, and @everyone only when it pinged | done | unit |
| MessageList > draws channel mentions as links to the channel, and asks for the rest of the guilds when one is unknown | done | unit |
| MessageList > draws a pasted channel link as the channel's mention, and leaves it a link for those who can't see it | done | unit |
| MessageList > opens links to the app's own pages in place, and others in a new tab | missing | unit |
| MessageList > marks messages from the current user as sent and others as received | partial | unit |
| MessageList > shows edit/delete buttons only for the current user's own hovered message | missing | unit |
| MessageList > calls handleEdit/handleDelete/handleReply with the message when clicked | missing | unit |
| MessageList > renders a reply snippet for messages with a parent | partial | unit |
| MessageList > renders an inline edit textarea for the message being edited | missing | unit |
| MessageList > shows a sent message's attachments as chips while editing, not their links | missing | unit |
| MessageList > keeps edits within maxPlaintextLength | missing | unit |
| MessageList > saves on Enter and cancels on Escape | missing | unit |
| MessageList > suggests emoji for a ":shortcode" typed while editing | missing | unit |
| MessageList > suggests mentions and channels while editing | done | unit |
| MessageList > goes back to the bottom when you send a message, not when someone else does | missing | unit |
| MessageList > keeps following when the content grows under it, and stops when you scroll up | partial | unit |
| loading older messages > asks for older messages when the top of the list is near | partial | unit |
| loading older messages > asks again as the user scrolls | partial | unit |
| loading older messages > stops asking once there is no more history | partial | unit |
| loading older messages > falls back to the letter picture when a profile pic fails to load | missing | unit |
| loading older messages > keeps rendered attachments mounted across re-renders (e.g. hovering a message) | missing | unit |
| loading older messages > keeps a sent message mounted when its temp id is swapped for the real one | missing | unit |
| loading older messages > keys rows by message so deleting one does not re-use its row for the next message | partial | unit |
| emoji > renders emoji as Twemoji images (not attachments) | missing | unit |
| emoji > shows emoji-only messages large | missing | unit |
| MessageList reactions > groups reactions into chips with counts, marking your own | missing | unit |
| MessageList reactions > offers a react button on hover, but not for messages still sending | missing | unit |
| MessageList reactions > offers the three emoji you react with most on hover, left of the buttons, reacting in one click | missing | unit |
| MessageList reactions > shows no quick reactions where you may not react | missing | unit |
| MessageList reactions > on mobile, a long press opens the message actions instead of a hover menu | missing | unit |
| MessageList reactions > on a computer, right-clicking a message opens its menu where it was clicked | missing | unit |
| a "poll ended" row > takes reactions and replies from its hover menu, and shows its reactions | missing | unit |
| a "poll ended" row > opens its menu on right-click, and has no Reply where you can't send | missing | unit |
| a "poll ended" row > draws nothing, reactions included, when its poll can't be read | missing | unit |
| a "poll ended" row > is named in the snippet of a reply to it | missing | unit |
| a "poll ended" row > on mobile, right-click (a long press on Android) does not open the desktop menu | missing | unit |
| a "poll ended" row > keeps the message being reacted to highlighted, and ignores hovering others | missing | unit |
| a webhook's message > shows its name and picture with an APP tag; either opens its webhook card | missing | unit |
| a webhook's message > shows a reply to one with that message's own name and picture | missing | unit |
| a webhook's message > draws its embeds, with markdown, links that tell nobody where they came from, and no-referrer images | missing | unit |
| a webhook's message > hides its embeds when it asked (SUPPRESS\_EMBEDS), and shows its files | missing | unit |
| a webhook's message > draws a bot's embeds and files too, with a BOT tag and its profile card | missing | unit |
| a webhook's message > puts an X beside a link preview, not the sender's own embeds, for those allowed to remove them | missing | unit |
| a webhook's message > drops the page preview of an event link (the event's card stands in), in guilds and encrypted chats | missing | unit |
| a webhook's message > doesn't show a file twice when an embed shows it | missing | unit |
| imported messages (history imports) > shows an unlinked author by the archive's name and initial, with the tag and its note | missing | unit |
| imported messages (history imports) > shows a linked member as themselves, with the importer's label and the archive's name | missing | unit |
| imported messages (history imports) > shows the archive's reactions as read-only counts, and has no Edit for your own | missing | unit |
| imported messages (history imports) > draws a reply to an unlinked author with their name | missing | unit |
| double-clicking a message (Settings → Appearance, per device) > does nothing by default | missing | unit |
| double-clicking a message (Settings → Appearance, per device) > replies, but not from a link, nor where replying isn't allowed | missing | unit |
| double-clicking a message (Settings → Appearance, per device) > toggles the chosen reaction; without Add Reactions, only takes yours off | missing | unit |
| double-clicking a message (Settings → Appearance, per device) > on a touch screen, two quick taps count (and its own dblclick doesn't again) | missing | unit |
| A spoiler ('\|\|text\|\|', from remarkDiscord): hidden until clicked (or Enter), then stays shown. | missing | line 76 |
| A channel mention ('&lt;#id>'): its icon and current name; clicking opens it. | done | line 98 |
| A mention (from rehypeMentions): '@name', highlighted more when it's you; a role in its colour; @everyone/@here as a mention only if the message pinged them (else plain text); a… | done | line 132 |
| A custom emoji; one that's been deleted (image gone) shows as ':name:' text. | done | line 164 |
| Emoji images from rehypeTwemoji, not attachments. | missing | line 173 |
| A link. A bare link to a guild channel (channelLink, as Copy Link gives it) is drawn as that channel's mention for those who can see the channel, and stays a link for everyone… | missing | line 181 |
| react-markdown blanks URLs with unknown schemes; let draft placeholders through so pending messages can show their attachments while uploading. | missing | line 217 |
| Drawn markdown (React elements, which can be drawn again anywhere) by text, per plugin list. | missing | line 235 |
| A message's text as markdown (attachments, emoji, mentions, spoilers). | missing | line 264 |
| A webhook's or a bot's embeds and files (people's messages have none), then the link previews the server made in a guild (server/linkPreviews.js; not those for links UrlPreviews… | missing | line 278 |
| Files an embed shows (attachment://…) aren't shown again, as in Discord. | missing | line 296 |
| A forwarded message (utils/forwardMarkup.js), as Discord's: "Forwarded", what it forwards beside a bar, and when that was first sent. | missing | line 325 |
| What MessageMarkdown and EmbedParts take from a message (only what they draw, so memo works). | missing | line 341 |
| A message's content on its own, outside the chat (the pinned messages list): as in the chat, without the menu, editor or reactions. | missing | line 345 |
| A message that's only a GIF site's link shows its GIF, not the link (as Discord does). | missing | line 356 |
| One message (with its reply snippet, hover menu, right-click menu and inline editor). | missing | line 370 |
| Memoised: MessageList gives each row only what concerns it (whether its menu shows, it's focused, edited or replied to) and the same functions every render, so a row redraws only… | missing | line 406 |
| Sends a message that couldn't be sent again (ChatPane). | missing | line 423 |
| It's being replied to (the composer's "Replying to"): marked until that's sent. | missing | line 449 |
| redraws the times when Settings → Date & time changes | missing | line 469 |
| and names when someone changes theirs | missing | line 473 |
| A message from a history import (ImportedMessage.jsx): linked to a member (drawn as them, with the archive's name when it differs) or not (the archive's name and picture). | missing | line 476 |
| A bot's ephemeral reply (only you see it, until you reload): nothing to do to it but dismiss it, so no menus, reactions or replies. | done | line 498 |
| Desktop: right-clicking opens its menu, except on a picture, a link, selected text or a text box (editing it), which have their own (PageMenus). | missing | line 510 |
| A message that's only a GIF site's link shows its GIF, not the link (as Discord does). | missing | line 528 |
| Not before the server has the message (it has no id yet). | missing | line 531 |
| Settings → Appearance → Double-click on a message (per device, utils/messageDoubleClick.js): nothing, reply, or toggle your reaction with the chosen emoji. | missing | line 535 |
| Pinned: a pin by the time (or after the text, without a header). | missing | line 544 |
| "edited", as a button opening the earlier versions (computers only: phones open them from the long-press sheet, so a tap on the message never opens them by accident). | missing | line 549 |
| Keep an open picker's outside-click handler from closing it before this toggles it. | missing | line 634 |
| A closed poll, a voice message, a forward and an imported message can't be edited. | missing | line 646 |
| Shift+click deletes without asking (ChatPane). | missing | line 665 |
| Compact: the time is in the left column already. | missing | line 726 |
| Group DMs: sent before messages were signed (the sender can't be verified), or a signature that doesn't match the sender. | missing | line 730 |
| DMs and groups: its header doesn't fit this row (delivered again, or moved). | missing | line 738 |
| Without a header to carry it, "edited" goes after the text. | missing | line 790 |
| Couldn't be sent (kept by ChatPane's useUnsentMessages until it's sent or deleted). | partial | line 808 |
| A "poll ended" row (PollEndNotice) as a message you can react and reply to, as Discord's poll results: the hover menu (quick reactions, Add Reaction, Reply), the reactions under… | missing | line 840 |
| How close to the top (in viewport heights) to start fetching older history, so it's usually in place before the user gets there. | missing | line 923 |
| redraws when Settings → Date & time changes | missing | line 935 |
| Discord's red line above the first unread message, "New" at its end; with the date in the middle when a new day starts there too (one line instead of two). | missing | line 943 |
| Chrome/Firefox keep the visible content still when things above it change size or are inserted (CSS scroll anchoring). | missing | line 957 |
| A plain (non-virtualized) scrolling list. | missing | line 962 |
| Older history after a jump (useChannel's jumpTo): newer pages load as you near the bottom, and the list doesn't stick to the bottom meanwhile. | done | line 1017 |
| Following the newest message (true until the user scrolls away from the bottom). | missing | line 1027 |
| The list's own height when last seen, to tell the list resizing apart from user scrolling. | missing | line 1029 |
| Manual anchoring only: the first visible row and its position within the content. | missing | line 1033 |
| The hover menu follows mouseenter/mouseleave, which only fire when the mouse moves: a row that moves under a still pointer (the next one, after the hovered message is deleted)… | missing | line 1061 |
| On a phone, straight to their full profile (no card: UserProfile). | missing | line 1088 |
| An unlinked archive author (history imports): their card, on phones too. | missing | line 1092 |
| Of the system rows, only "poll ended" ones take replies (PollEndRow). | missing | line 1101 |
| The rows are memoised, so they get the same functions every render, which call the ones given now; one not given stays missing (rows check for some). | missing | line 1114 |
| Start or stop following the newest message. | missing | line 1162 |
| How far from the very bottom still counts as at the bottom (PINNED\_TOLERANCE\_PX). | missing | line 1172 |
| Keep the view where it should be after the content changed: at the bottom if we're following new messages, otherwise (without native anchoring) with the anchor row still. | missing | line 1193 |
| Older history after a jump isn't the bottom to follow. | missing | line 1225 |
| The list itself just changed height (keyboard / mobile emoji panel). | missing | line 1232 |
| Only the user scrolling up stops the following. | missing | line 1242 |
| Content may have shifted since the anchor was recorded (e.g. an image above loaded in the same frame as this scroll): correct that before recording the new position. | missing | line 1254 |
| After messages change (older page prepended, new message appended, …), before paint. | missing | line 1265 |
| Sending a message (it shows at once as pending) goes back to the bottom, like Discord. | missing | line 1269 |
| Keep fetching until the viewport is filled or history runs out. | missing | line 1276 |
| Rows changing size (images/videos loading, code highlighting, edits), and the list itself changing height (keyboard or mobile emoji panel opening). | missing | line 1281 |
| What comes before the first message (a thread's start), once history reaches it. | missing | line 1310 |
| A poll's result when it closed, a pin, a call; group DMs: membership changes, between the messages. | missing | line 1317 |

### `hooks/useChatDestinations.js`

**missing** · 52 lines · The chats you can send something to (ForwardDialog, ShareDialog): your notes, then people and groups in the DM list's order (latest message first; no one blocked), then every guild's text channels you may send in, in the rail's order (the guilds not opened yet are loaded once).

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/permissions.js`, `utils/groupDisplay.js`, `utils/blocks.js`, `utils/friends.js`

Verify: no test of its own; through `src/components/ShareDialog.test.jsx`; on screen through `node e2e/forward.mjs`, `node e2e/share.mjs`

### `utils/chatDestinations.js`

**missing** · 16 lines · The share screen's order (ShareDialog): the chats you last sent to first, newest first (GET /recent-chats: [{ kind: 'dm' \| 'group' \| 'channel', id, at }], a DM to yourself being your notes), then the rest in 'destinations'' own order (hooks/useChatDestinations).

Verify: `npx vitest run src/utils/chatDestinations.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| orderByRecent > puts where you last sent first, newest first, then the rest as they were | missing | unit |
| orderByRecent > leaves out chats you can no longer send to | missing | unit |
| orderByRecent > keeps the order while the recent chats are loading | missing | unit |

### `services/chatSend.js`

**missing** · 84 lines · Sends 'text' to a chat without opening it (the share screen, components/ShareDialog.jsx), exactly as that chat's own message box would: encrypted in your notes, DMs and group DMs (with the same keys and checks: never a contact's key straight from the server), plain in a guild channel.

Needs: `i18n/index.js`, `utils/errors.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/groupService.js`, `services/contactKeys.js`, `services/dmService.js`, `utils/attachmentMarkup.js`, `services/guildService.js`, `services/groupSend.js`, `services/linkPreviewCrypto.js`, `services/linkPreviewService.js`

Verify: `npx vitest run src/services/chatSend.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| sendToChat (the share screen) > encrypts a DM with the key the device trusts, never the server's as it is | missing | unit |
| sendToChat (the share screen) > refuses a DM whose keys changed | missing | unit |
| sendToChat (the share screen) > sends your notes to yourself, with the notes key | missing | unit |
| sendToChat (the share screen) > sends to a group and a guild channel | missing | unit |
| Their keys changed (or are broken): only their chat can show that and let you accept them. | missing | line 47 |

### `components/ShareDialog.jsx`

**missing** · 229 lines · Whatever another app shared to the Android app, while one waits (services/shareService.js).

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/android.js`, `utils/errors.js`, `services/attachmentUpload.js`, `services/shareService.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/group/GroupPicture.jsx`, `components/guild/Modal.jsx`, `components/guild/ChannelIcon.jsx` and 5 more

Verify: `npx vitest run src/components/ShareDialog.test.jsx`; `node e2e/share.mjs`, `node e2e/forward.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.btn` | 142 | missing | by hand |
| change | textarea “Add a message” | 170 | missing | unit |
| change | search “Search” | 179 | missing | by hand |
| change | checkbox | 209 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ShareDialog > lists where you last sent first, and searches | missing | unit |
| ShareDialog > uploads once, sends to every chat picked, and retries only the ones that failed | missing | unit |
| ShareDialog > won't send a file over the limit | missing | unit |
| ShareDialog > takes tracking out of shared links when asked to | missing | unit |
| ShareDialog > shares text alone | missing | unit |
| The share screen (as Discord's): what was shared, a message to go with it, and the chats to send it to, several at once, the ones you last sent to first (GET /recent-chats), with… | missing | line 38 |
| keys already sent to (a retry skips them) | missing | line 54 |
| the files' markup, once uploaded | missing | line 57 |

### `components/BotModal.jsx`

**done** · 144 lines · A bot's form ("modal", opened by its answer to a command or button; interactionService showBotModal): its text inputs and choices, checked here as the bot asked, then sent to it (submitModal).

Needs: `i18n/index.js`, `utils/botComponents.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `components/MessageReactions.jsx`, `services/interactionService.js`

Native: `client/src/bots.rs`, `app/src/bot_form.rs`. `node native/compare/buttons.mjs`.

Verify: `npx vitest run src/components/BotModal.test.jsx`; `node e2e/components.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.bot-select-option` | 27 | done | components.mjs |
| click | button “Cancel” | 75 | done | unit |
| submit | form | 88 | done | by hand |
| change | textarea `.form-control` | 101 | done | by hand |
| change | input `.form-control` | 113 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| BotModal > shows a bot's form with its fields, prefilled values and defaults | done | unit |
| BotModal > checks the answers as the bot asked before sending them, then closes | done | unit |
| BotModal > keeps the form open with the error when sending fails, and Cancel closes it | done | unit |

### `services/keyboardContent.js`

**missing** · 47 lines · GIFs and stickers from the phone's keyboard (the Android app's 'keyboardContent' event, KeyboardContent.java): { id, uri, name, type, size }.

Needs: `i18n/index.js`, `utils/android.js`, `services/toasts.js`

Verify: `npx vitest run src/services/keyboardContent.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| keyboardFileName > adds the extension of its type when the name has none | missing | unit |
| keyboardFileName > keeps a name that has one | missing | unit |
| receiveKeyboardContent > reads the file, pastes it into the focused box and lets the keyboard go | missing | unit |
| receiveKeyboardContent > says so when the box takes no pictures | missing | unit |
| receiveKeyboardContent > lets the keyboard go when the file can't be read | missing | unit |
| Pastes 'file' into 'target': true if something took it. | missing | line 21 |

### `components/ContactKeyWarning.jsx`

**done** · 37 lines · Shown instead of a conversation whose keys can't be trusted (see contactKeys.js).

Needs: `i18n/index.js`

Native: `warning` in `app/src/direct/mod.rs`. `node native/compare/direct.mjs`.

Verify: no test of its own; through `src/components/Dm.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Accept the new key” | 31 | done | by hand |

### `components/SafetyNumberDialog.jsx`

**done** · 66 lines · Compare this number with the other person (in person or on a call).

Needs: `i18n/index.js`, `utils/errors.js`, `services/keyStore.js`, `services/contactKeys.js`, `services/safetyNumber.js`

Native: `app/src/safety_number.rs`. `node native/compare/safety.mjs <folder> all`.

Verify: `node e2e/safetynumbers.mjs`; no test of its own; through `src/components/Dm.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | div `.safety-number-backdrop` | 35 | done | by hand |
| click | div “Safety number with {{name}}” | 36 | done | by hand |
| click | button “Mark as not verified / Mark as verified” | 54 | done | safetynumbers.mjs |
| click | button “Close” | 58 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| My own identity key comes from my own key backup, not from the server. | done | line 17 |

### `components/CommandSuggestions.jsx`

**done** · 71 lines · The "/" list above the message box in a guild channel (like EmojiSuggestions, styled the same): the channel's bot commands matching what's typed after "/" ('entries' from commandEntries/searchCommands, already in groupCommandsByBot's order, so arrow keys go down the list as drawn), one section per bot under its picture and name.

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/commandOptions.js`, `components/Avatar.jsx`

Verify: `node e2e/commandsections.mjs`, `node e2e/commands.mjs`; no test of its own; through `src/components/Composer.test.jsx`

Native: `app/src/commands/list.rs`. `node native/compare/commands.mjs`.

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, mousemove | div `.emoji-suggestion` | 46 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Inside the list only (scrollIntoView would also scroll the page around it). | done | line 19 |
| Not mouseenter: that also fires when the list scrolls under a resting pointer. | done | line 55 |

### `hooks/useCommandAutocomplete.js`

**done** · 37 lines · Suggestions for the autocomplete option 'focused' of command 'entry' while its value is typed ('values'): asked of the bot (interactionService.autocomplete) once typing pauses for 250 ms, with the other options as filled in so far.

Needs: `utils/commandOptions.js`, `services/interactionService.js`

Verify: no test of its own; through `src/components/CommandComposer.test.jsx`; on screen through `node e2e/commands.mjs`, `node e2e/commandsections.mjs`

Native: `app/src/commands/filling.rs`. `node native/compare/commands.mjs`.

### `components/CommandComposer.jsx`

**done** · 229 lines · The message box in "command mode" (like Discord's), once a bot command was picked from the "/" list: '/name sub' and a field for each of its options (text, numbers, true/false, a member, role or channel from the guild, a file; a list for options with choices, and the bot's suggestions for autocomplete ones).

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/commandOptions.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `services/interactionService.js`, `hooks/useCommandAutocomplete.js`

Verify: `npx vitest run src/components/CommandComposer.test.jsx`; `node e2e/commands.mjs`, `node e2e/commandsections.mjs`, `node e2e/android.mjs`, `node e2e/attachpanel.mjs` (and 9 more scripts that touch it)

Native: `app/src/commands/filling.rs`. `node native/compare/commands.mjs`.

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select | 84 | done | by hand |
| change | select | 93 | done | by hand |
| change | select | 101 | done | by hand |
| change | select | 108 | done | by hand |
| change | select | 115 | done | by hand |
| change | select | 127 | done | by hand |
| change | file | 133 | done | by hand |
| change | number | 138 | done | by hand |
| focus, blur, change | text | 156 | done | by hand |
| mousedown | span `.command-option-choice` | 171 | done | commands.mjs |
| submit, keydown | form “Use /{{name}}” | 192 | done | by hand |
| click | button “Stop using this command” | 197 | done | by hand |
| key | `Escape` |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| the "/" command picker > lists slash commands (subcommands as their own entries) and filters them | done | unit |
| the "/" command picker > runs a command with its options in Discord's shape once the required ones are filled | done | unit |
| the "/" command picker > nests a subcommand's options and offers the guild's members | done | unit |
| the "/" command picker > keeps the fields and says so when the bot doesn't answer; Escape leaves | done | unit |
| the "/" command picker > asks the bot for suggestions once typing pauses, and uses the one picked | done | unit |
| the "/" command picker > never appears outside guild channels | done | unit |

### `hooks/useChannelCommands.js`

**done** · 57 lines · The bot commands someone may use in a guild channel (interactionService.fetchCommands), kept for a little while per channel so the "/" picker and the Apps menus open at once; asked again (in the background) whenever one opens after that.

Needs: `services/interactionService.js`

Verify: no test of its own; through `src/components/Composer.test.jsx`, `src/components/guild/GuildView.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

Native: `client/src/commands.rs` (`Kept`). `node native/compare/commands.mjs`.

### `components/PollDialog.jsx`

**partial** · 280 lines · An answer's box: one line that grows to show all of a long answer (up to MAX\_OPTION\_LENGTH) instead of scrolling sideways.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/pollMarkup.js`, `components/Icon.jsx`, `components/guild/Modal.jsx`, `components/EmojiPicker.jsx`, `components/MessageReactions.jsx`, `utils/reactionPickerPosition.js`

Native: `app/src/poll_dialog.rs`, `choices.rs`. `node native/compare/polls.mjs`.

Verify: `node e2e/polls.mjs`; no test of its own; through `src/components/Composer.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change, keydown | textarea `.form-control` | 35 | partial | by hand |
| click | button “Cancel” | 146 | partial | by hand |
| submit | form `.vc-form` | 153 | partial | by hand |
| change | input “What would you like to ask?” | 155 | partial | by hand |
| mousedown, click | button “Change the emoji of answer {{number}} / Add an emoji to answer {{number}}” | 172 | partial | by hand |
| click | button “Remove the emoji of answer {{number}}” | 186 | partial | by hand |
| click | button “Remove answer {{number}}” | 204 | partial | by hand |
| click | button “+ Add another answer” | 219 | partial | polls.mjs |
| change | select `.form-select` | 230 | partial | by hand |
| change | checkbox | 243 | partial | by hand |
| change | checkbox | 251 | partial | by hand |
| change | checkbox | 259 | partial | by hand |
| key | `Enter` |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Making a poll, or editing one ('poll'): a question and 1 to MAX\_POLL\_OPTIONS answers (empty rows are left out), each with an optional emoji (the smiley button: the emoji picker),… | partial | line 53 |
| Focus the new answer once it's there. | partial | line 101 |
| A click outside while picking an emoji only closes the picker (so does Escape, see Modal). | partial | line 142 |
| Don't let the open picker's outside-click handler close it before this toggles. | partial | line 179 |
| A poll from before durations runs until its author ends it. | partial | line 237 |

### `components/TimestampDialog.jsx`

**partial** · 87 lines · One format to choose: how the time reads in it (a relative one counting), and its name.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/guild/Modal.jsx`, `utils/eventDisplay.js`, `utils/timestamps.js`

Native: `app/src/timestamp_dialog.rs`, `when.rs`, `client/src/dates/typed.rs`. `node native/compare/timestamps.mjs`.

Verify: `node e2e/timestamps.mjs`; no test of its own; through `src/components/Composer.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | radio | 13 | partial | by hand |
| click | button “Cancel” | 46 | partial | by hand |
| submit | form `.vc-form` | 53 | partial | by hand |
| change | date “Date” | 56 | partial | timestamps.mjs |
| change | time “Time” | 64 | partial | timestamps.mjs |

### `utils/forwardPreview.js`

**partial** · 20 lines · What a message being forwarded says, on one line (ForwardDialog, the message box's "Forwarding a message" bar): files by name, spoilers hidden, custom emoji ':name:', people by the name everyone's profile gives (the chat it goes to may not know them), channels from 'channels' (ChannelMentionContext's).

Needs: `utils/profiles.js`, `utils/attachmentMarkup.js`, `emoji/customEmoji.js`, `utils/mentions.js`, `utils/remarkDiscord.js`

Native: `brief` in `client/src/chat/brief.rs`. `node native/compare/acting.mjs`.

Verify: no test of its own; through `src/components/Composer.test.jsx`; on screen through `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`

### `components/Composer.jsx`

**partial** · 756 lines · "/", "/we": a bot command being picked (the whole message so far).

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/errors.js`, `utils/commandOptions.js`, `utils/forwardMarkup.js`, `utils/attachmentMarkup.js`, `services/draftStore.js`, `services/forwardStore.js`, `components/Icon.jsx`, `hooks/useBackCloses.js`, `emoji/customEmoji.js` and 22 more

Verify: `npx vitest run src/components/Composer.test.jsx src/components/TimeShortcut.test.jsx`; `node e2e/pollendreplies.mjs`, `node e2e/forward.mjs`, `node e2e/mobileedit.mjs`, `node e2e/polls.mjs` (and 40 more scripts that touch it)

Native: `app/src/composer.rs`. `node native/compare/composer.mjs`, `node native/compare/writing.mjs`, `node native/compare/suggesting.mjs`.

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button “Stop editing” | 534 | missing | mobileedit.mjs |
| click | button “Don't forward” | 553 | partial | unit |
| click | button “×” | 564 | partial | by hand |
| click | button “×” | 573 | partial | by hand |
| submit | form `.commandEntry` | 594 | partial | by hand |
| mousedown, click | button “Add” | 596 | missing | unit |
| click | button “Upload a file” | 612 | missing | forward.mjs |
| click | button “Create poll” | 620 | missing | unit |
| click | button “Create thread” | 630 | done | unit |
| click | button “Voice message” | 640 | missing | unit |
| click | button “Timestamps” | 649 | missing | unit |
| mousedown, click | button “Show keyboard / Emoji” | 686 | missing | unit |
| mousedown | button “Save / Send” | 700 | partial | unit |
| key | `ArrowDown` |  | partial | unit |
| key | `ArrowUp` |  | partial | by hand |
| key | `Enter` |  | partial | unit |
| key | `Tab` |  | partial | unit |
| key | `Escape` |  | partial | unit |
| listens | `pointerdown` on document |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| the message box’s + button > on a computer, a menu that can start a thread where threads can be started | missing | unit |
| the message box’s + button > has no Create thread elsewhere | missing | unit |
| the message box’s + button > on a phone, opens the panel instead, and the emoji panel closes it | missing | unit |
| voice messages > on a computer, recorded from the + menu and sent as their own message | missing | unit |
| voice messages > Escape deletes a recording | missing | unit |
| voice messages > on a phone, a mic in Send’s place while the box is empty: hold to record, let go to send | missing | unit |
| voice messages > on a phone, sliding left cancels and sliding up locks | missing | unit |
| voice messages > no mic in a bot DM, nor while editing | missing | unit |
| forwarding > shows the message waiting to be forwarded here, and sends it alone | partial | unit |
| forwarding > sends the forward first, then what was typed | partial | unit |
| forwarding > × takes it back; another chat has none | partial | unit |
| @time > offers "@time" after the people for "@ti", and picking it lists the formats | partial | unit |
| @time > works where there are no people to mention (notes) | partial | unit |
| @time > puts the time the words say in, in the format picked | partial | unit |
| @time > is now for "@time" alone, with someone called "time" after the formats | partial | unit |
| @time > shows a hint for words that aren't a time, and lets Enter through | partial | unit |
| @time > isn't "@timer" or an email address | partial | unit |
| The message box under a conversation (MessageEditor: 'inputRef' is its handle), writing to 'chatName' (a person, or "#channel"; null while the chat can't be sent to yet), with… | missing | line 43 |
| Bot commands (guild channels only), and the one being filled in (command mode). | missing | line 132 |
| The conversation an edit ('editing') started in, while there is one. | missing | line 136 |
| Emoji from the picker (Unicode, or '&lt;:name:id>'). | missing | line 148 |
| Mobile: not focused (as emoji), so the + panel stays open for more and the keyboard down. | missing | line 159 |
| Voice messages: what's being recorded, and (a phone's hold) how far the finger slid left. | partial | line 164 |
| Files dragged in anywhere on the window are attached (FileDropOverlay while dragging). | partial | line 170 |
| A photo picked in the + panel and tapped again: taken back out of the message. | missing | line 212 |
| The message being edited isn't a draft, nor typing; putting a draft back isn't typing (nor turns its ":shortcode:" into emoji). | missing | line 240 |
| Placeholders are much shorter than the final attachment URLs, so check the length the message will have once they're swapped in. | partial | line 292 |
| Lets the pending message show attachments from the local files while they upload. | partial | line 314 |
| The forward waiting here, as its own message (one that can't be sent stays in the chat, with Retry, like any). | partial | line 332 |
| Emptied (or only whitespace left): the same as cancelling. | missing | line 343 |
| Starting an edit puts the message in the box, ready to type (the keyboard comes up); ending it empties the box, unless the conversation changed meanwhile (its draft is there). | missing | line 358 |
| Only when another message starts or stops being edited, not when this one changes. eslint-disable-next-line react-hooks/exhaustive-deps | missing | line 373 |
| A GIF from the picker goes straight out as its own message (like Discord), replying if a reply is set up; whatever is typed in the box stays there. | partial | line 377 |
| A recorded voice message goes out as its own message (as Discord's), replying if a reply is set up; whatever is typed stays in the box. | partial | line 390 |
| A poll goes out as its own message, replying if a reply is set up (like a GIF). | missing | line 420 |
| Opening a conversation puts back what was left typed in it, with its attachments (brought back by useAttachmentDrafts just before: its effect runs first). | partial | line 427 |
| Only when the conversation changes ('attachments' is new every render). eslint-disable-next-line react-hooks/exhaustive-deps | missing | line 440 |
| Ready to type in a conversation just opened, unless another text box has the focus (a search left open after jumping to a result). | partial | line 444 |
| Opening the "/" list asks for the channel's commands again (they may have changed). | missing | line 455 |
| Escape cancels a reply (not while it's closing a dialog or deleting a recording). | partial | line 484 |
| The tray only shows drafts still referenced from the text; unreferenced ones are kept until send so that undoing a deletion brings them back. | partial | line 496 |
| Phone: the panels in the keyboard's place are an entry in history, so Back (and swiping to the list, which goes back past it) closes them rather than leaving the chat. | missing | line 502 |
| A phone's mic button takes Send's place while there's nothing to send (as in Discord). | missing | line 508 |
| Mobile: the box keeps the keyboard's state until toggleAdd decides, and the emoji panel's outside-click handler doesn't close it first (the button would drop away from under the… | missing | line 602 |
| Don't let the picker's outside-click handler close it before this toggles. | missing | line 691 |
| An icon like the emoji button beside it (the word stays, for screen readers), in the accent once there's something to send. | missing | line 698 |
| The message box keeps focus, so a phone's keyboard stays up for the next message (and doesn't come up if it was down). | missing | line 703 |
| Mobile: not focused (as emoji), so the keyboard stays down. | missing | line 723 |

### `components/TypingIndicator.jsx`

**partial** · 44 lines · "Alice is typing…", "Alice and Bob are typing…", "Alice, Bob and Cal are typing…", then "Several people are typing…" (like Discord), names in bold.

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/typing.js`, `utils/blocks.js`

Verify: `npx vitest run src/components/TypingIndicator.test.jsx`; `node e2e/drafts.mjs`, `node e2e/typing.mjs`, `node e2e/christmas.mjs`, `node e2e/halloween.mjs`

Native: `app/src/typing.rs`. `node native/compare/composer.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| TypingIndicator > names up to three people in bold, then gives up | partial | unit |
| "Alice is typing…" with three bouncing dots, just above the message box. | partial | line 20 |

### `components/MessageActionSheet.jsx`

**missing** · 201 lines · Mobile: what a long press on a message opens (in place of the desktop hover menu).

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `hooks/useBackCloses.js`, `emoji/emojiContext.js`, `emoji/customEmojiContext.js`, `utils/reactions.js`, `emoji/quickReactions.js`

Verify: `npx vitest run src/components/MessageActionSheet.test.jsx`; `node e2e/messagemenu.mjs`, `node e2e/pollendreplies.mjs`, `node e2e/edithistory.mjs`, `node e2e/forward.mjs` (and 6 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, clickcapture, click | div `.action-sheet-backdrop` | 70 | missing | by hand |
| click | div “Message actions” | 81 | missing | unit |
| click | button “React with {{name}}” | 90 | missing | by hand |
| click | button “More reactions” | 101 | missing | unit |
| click | button “Delete” | 115 | missing | unit |
| click | button “Cancel” | 118 | missing | by hand |
| click | button “View reactions” | 125 | missing | unit |
| click | button “Reply” | 130 | missing | unit |
| click | button “Forward” | 135 | missing | messagemenu.mjs |
| click | button “Edit” | 140 | missing | unit |
| click | button “Unpin message / Pin message” | 145 | missing | messagemenu.mjs |
| click | button “Create thread” | 150 | missing | by hand |
| click | button “Copy text” | 155 | missing | unit |
| click | button “Edit history” | 160 | missing | edithistory.mjs |
| click | button “Remove previews” | 165 | missing | by hand |
| click | button `.action-sheet-item` | 173 | missing | messagemenu.mjs |
| click | button “This wasn't me” | 181 | missing | history-import.mjs |
| click | button “Report Message” | 186 | missing | messagemenu.mjs |
| click | button “Delete” | 191 | missing | unit |
| key | `Escape` |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageActionSheet > offers quick reactions, those you react with most first | missing | unit |
| MessageActionSheet > offers reply, edit, copy and delete for your own message; delete asks first | missing | unit |
| MessageActionSheet > leaves out edit and delete on someone else's message | missing | unit |
| MessageActionSheet > only offers copying for a message still sending | missing | unit |
| MessageActionSheet > closes with Back | missing | unit |
| MessageActionSheet > closes on the backdrop, not on the sheet | missing | unit |
| MessageActionSheet > ignores the click from lifting the finger that opened it | missing | unit |
| MessageActionSheet > leaves out View reactions while the message has none | missing | unit |
| MessageActionSheet > opens who reacted from View reactions | missing | unit |
| MessageActionSheet > lists a guild bot's message commands under Apps | missing | unit |
| Lifting the finger that long-pressed the message fires a click where it is, which is now on this sheet (or its backdrop). | missing | line 49 |

### `components/MessageMenu.jsx`

**partial** · 115 lines · Desktop: a message's right-click menu, Discord style (the phone's long press opens MessageActionSheet instead).

Needs: `i18n/index.js`, `utils/profiles.js`, `components/ContextMenu.jsx`, `emoji/emojiContext.js`, `emoji/customEmojiContext.js`, `utils/reactions.js`, `emoji/quickReactions.js`

Native: `app/src/messages/tools.rs`, `app/src/chat_pane.rs`. `node native/compare/acting.mjs`.

Verify: `npx vitest run src/components/MessageMenu.test.jsx`; `node e2e/messagemenu.mjs`, `node e2e/frequentreactions.mjs`, `node e2e/notificationclear.mjs`, `node e2e/reactions.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “React with {{name}}” | 97 | missing | by hand |
| menu item | “Add Reaction” |  | partial | unit |
| menu item | “View Reactions” |  | partial | unit |
| menu item | “Reply” |  | partial | unit |
| menu item | “Forward” |  | partial | unit |
| menu item | “Edit Message” |  | partial | unit |
| menu item | “Unpin Message / Pin Message” |  | partial | unit |
| menu item | “Create Thread” |  | done | by hand |
| menu item | “Copy Text” |  | partial | unit |
| menu item | “Edit history” |  | partial | by hand |
| menu item | “Remove Previews” |  | missing | by hand |
| menu item | “Apps” |  | done | unit |
| menu item | “This wasn't me” |  | missing | by hand |
| menu item | “Report Message” |  | missing | messagemenu.mjs |
| menu item | “Delete Message” |  | partial | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| MessageMenu > offers everything for your own message | missing | unit |
| MessageMenu > leaves out editing and deleting someone else's message, and pinning when you can't | partial | unit |
| MessageMenu > lets a moderator delete anyone's message, and says Unpin for a pinned one | missing | unit |
| MessageMenu > offers Forward after Reply when the message can be forwarded | partial | unit |
| MessageMenu > only offers copying for a message still sending | partial | unit |
| MessageMenu > doesn't offer reacting where you can't | missing | unit |
| MessageMenu > offers View Reactions once the message has some, even to those who can't react | partial | unit |
| MessageMenu > has no View Reactions without reactions (poll votes not counting) or without a handler | partial | unit |
| MessageMenu > still offers View Reactions without Add Reactions | partial | unit |
| MessageMenu > reacts in one click from the quick reactions, marking your own | partial | unit |
| MessageMenu > runs the picked action and closes; Add Reaction opens the picker where it was clicked | partial | unit |
| MessageMenu > passes the click to Delete (Shift skips the question) | partial | unit |
| MessageMenu > closes as soon as the text is copied, saying nothing | partial | unit |
| MessageMenu > shows a failed copy in the menu | missing | unit |
| MessageMenu > lists a guild bot's message commands under Apps, and runs the one picked | done | unit |
| MessageMenu > has no Apps without message commands | done | unit |
| Who reacted with what (ReactionsDialog), also for those who can't react. | missing | line 60 |

### `components/PinnedMessages.jsx`

**done** · 139 lines · The chat's pinned messages, most recently pinned first: floating under the header's pin button ('anchor', its rect) on a computer, over the whole screen on a phone.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/MessageList.jsx`

Native: `app/src/talk/pins.rs`, `app/src/talk/panel.rs`. `node native/compare/pins.mjs <folder> all`.

Verify: `node e2e/pins.mjs`, `node e2e/dmsearch.mjs`, `node e2e/search.mjs`; no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Close” | 88 | done | by hand |
| click | button “Jump” | 115 | done | pins.mjs |
| click | button “Unpin” | 117 | done | pins.mjs |
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| loadPins is a new function every render; pinsVersion says when to load again. | done | line 41 |

### `components/EditHistoryDialog.jsx`

**partial** · 77 lines · An edited message's versions, oldest first, ending with what it says now (Edit history in docs/messages.md).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/errors.js`, `utils/attachmentMarkup.js`, `components/guild/Modal.jsx`, `components/MessageList.jsx`

Native: `app/src/messages/versions.rs`. `node native/compare/acting.mjs`.

Verify: `npx vitest run src/components/EditHistoryDialog.test.jsx`; `node e2e/edithistory.mjs`, `node e2e/groups.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Close” | 38 | partial | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| EditHistoryDialog > lists the earlier versions oldest first, then what the message says now | partial | unit |
| EditHistoryDialog > says when nothing earlier was kept, and when loading fails | partial | unit |

### `components/ForwardDialog.jsx`

**partial** · 80 lines · Forward a message (as Discord's): pick where it goes (your notes, a DM, a group DM or a guild text channel you may write in), which opens that chat with the message waiting in its message box ("Forwarding a message", forwardStore), to add a message of your own and send.

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `services/forwardStore.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/group/GroupPicture.jsx`, `components/guild/Modal.jsx`, `components/guild/ChannelIcon.jsx`, `hooks/useChatDestinations.js`, `utils/forwardPreview.js`

Native: `app/src/forward.rs`. `node native/compare/acting.mjs`.

Verify: `node e2e/forward.mjs`, `node e2e/share.mjs`; no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | search “Search” | 44 | partial | by hand |
| click | button `.user-picker-row` | 56 | partial | share.mjs |

### `hooks/useReactions.js`

**partial** · 167 lines · Reacting to messages in a conversation (useConversation) or channel (useChannel): adding and removing your own reactions, and which message the reaction picker is open for.

Needs: `i18n/index.js`, `utils/pollMarkup.js`, `services/toasts.js`

Native: `OpenChat::react`. `node native/compare/reacting.mjs`.

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Reactions being added or removed ("&lt;messageId>\|&lt;emoji>"), so a double tap doesn't do it twice. | partial | line 30 |
| Opens the picker for 'msg' next to 'anchor' (again for the same message closes it). | partial | line 35 |
| Adds 'emoji' to 'msg' as a reaction from this user, or removes it if they already have. | partial | line 47 |
| The websocket may have delivered it already. | partial | line 61 |
| An emoji picked in the picker. Picking one you've already reacted with leaves it as is (tapping its chip removes it). | partial | line 74 |
| The websocket may have delivered it already. | partial | line 87 |
| Sets your vote in the poll 'msg' is to exactly 'optionIds' ([]: removes it; see planVotes). | partial | line 126 |
| Adds answer 'text' to the open poll 'msg', resolving to its id. | partial | line 132 |

### `hooks/useNewDivider.js`

**partial** · 63 lines · Where the chat's "New" divider goes (Discord's red line): the id of the first message to draw it above, or null for none.

Verify: `npx vitest run src/hooks/useNewDivider.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `focus` on window |  | partial | unit |
| listens | `blur` on window |  | partial | unit |
| listens | `visibilitychange` on document |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| useNewDivider > keeps where the chat's unread started, as opening it said | partial | unit |
| useNewDivider > starts over in another chat, never taking the last chat's | partial | unit |
| useNewDivider > goes when you send a message | partial | unit |
| useNewDivider > moves to the first message that comes while the window is in the background | partial | unit |
| Whatever the hook still holds is the last chat's. | partial | line 18 |
| Set while the window is hidden or in the background: the next message from someone else moves the divider to it (once per time away). | partial | line 26 |

### `hooks/useUnsentMessages.js`

**partial** · 109 lines · Sending in a chat (ChatPane), keeping what couldn't be sent.

Needs: `services/unsentStore.js`

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

Native: `client/src/chat/unsent.rs`, `client/src/chat/files.rs`, `app/src/messages/open.rs`. `node native/compare/writing.mjs`.

| Behaviour or edge case | Status | From |
|---|---|---|
| Right after 'chatId' changes, 'messages' are still the last chat's until the chat hook replaces them: they don't count until then. | partial | line 26 |
| Sends ({ text, replyTo, localAttachments, resolveText }, as sendMessage takes them). | partial | line 53 |
| Ids only grow: anything saved after this was sent has a higher one. | partial | line 67 |
| The text as sent: with its attachments' links once they're uploaded. | partial | line 69 |
| Sends it again (throws if that fails too; it's kept again). | partial | line 77 |

### `services/pollService.js`

**partial** · 32 lines · Telling the server when a poll closes, so it posts the "poll ended" row then (server pollTimers.js).

Needs: `utils/api.js`

Native: `Chat::time_poll`, `Chat::end_poll`.

Verify: no test of its own; through `src/hooks/useChannel.test.jsx`; on screen through `node e2e/account.mjs`, `node e2e/history-import.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Ends it now (after the poll's own text says so): its row is posted at once. | partial | line 12 |
| The reactions of the poll 'messageId' in a guild channel as the server shows them to you: { reactions, hidden\_voters } (null once it no longer holds votes back, see server… | missing | line 18 |

### `components/ChatPane.jsx`

**partial** · 835 lines · The body of a chat, shared by DMs (Dm) and guild channels (GuildChannel): the messages, the composer, reactions (the floating or docked picker), the desktop right-click menu and the mobile action sheet, plus the state they share: reply target, the message being edited, the composer's error line and which emoji picker is open (never both).

Native: `app/src/chat_pane.rs`, so far with its messages, typing, composer, and what's done with a message.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/typing.js`, `utils/errors.js`, `utils/commandOptions.js`, `utils/pollMarkup.js`, `utils/forwardMarkup.js`, `utils/attachmentMarkup.js`, `components/guild/ConfirmDialog.jsx`, `emoji/customEmoji.js`, `emoji/emojiContext.js` and 32 more

Verify: `node e2e/account.mjs`, `node e2e/history-import.mjs`, `node e2e/offline.mjs`, `node e2e/roles.mjs` (and 1 more scripts that touch it); no test of its own; through `src/components/BotDm.test.jsx`, `src/components/Dm.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Jump to present” | 596 | done | history-import.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| Opens the picture a link from the desktop app asks for, when it's in this chat (useImageLink). | missing | line 79 |
| Shown from the offline copy (services/offlineCopy.js): read-only, only Copy is left. | partial | line 125 |
| A guild channel or thread (not encrypted, chat id "channel-&lt;id>"): its bots' commands, for the "/" list (Composer) and the message menus' Apps. | done | line 151 |
| The composer's emoji picker. It and the reaction picker are never open together. | missing | line 171 |
| A poll being edited: { msg, poll } (polls are edited in PollDialog, not inline). | missing | line 193 |
| A closed poll, a voice message, a forward and an imported message can't be edited. | partial | line 205 |
| The menus of a "poll ended" row (the only system row with any, MessageList's PollEndRow): reactions and Reply, nothing that changes or removes it. | missing | line 212 |
| For jumping to a message, which waits for older pages: always the newest conversation. | partial | line 217 |
| Only messages saved in the channel (not ephemeral, pending or failed ones). | missing | line 267 |
| Copies what the message says (a forward: what it forwards); attachments become their names (their links carry the decryption key, which shouldn't end up pasted elsewhere), custom… | partial | line 284 |
| The inline editor opens focused, with the cursor at the end (on a phone the message box takes the message instead, see Composer's 'editing'). | partial | line 325 |
| Phone: the message box saving the message it's editing. | missing | line 339 |
| Emptied (or only whitespace left): the same as cancelling. | partial | line 348 |
| Sends a poll, then tells the server when it closes (for its "poll ended" row). | missing | line 366 |
| Also after a retry (it's kept if it can't be sent). | missing | line 371 |
| A message that couldn't be sent (useUnsentMessages): Retry sends it again, Delete forgets it. | partial | line 384 |
| The author ends their poll now: an edit that stamps the time (see pollMarkup's endPoll), so it's closed for everyone at once, then the server posts its "poll ended" row. | missing | line 396 |
| The hover and right-click menus' delete: asks first (with the message shown), unless Shift is held. | partial | line 417 |
| "Remove previews" on a guild message (useChannel), for its author or a moderator, while it has some: the server's, a bot's, or the app's own (YouTube players, invite cards). | done | line 434 |
| The menus' "Remove previews" (asked for already, so no question). | done | line 451 |
| The X beside a preview (MessageList): asks first, unless Shift is held, as Discord does. | missing | line 454 |
| Scrolls the chat to message 'id' (loading older history until it's there) and flashes it. | partial | line 460 |
| A guild channel loads the page around it at once (useChannel's jumpTo: its history can reach years back, imported), then waits for it to be drawn; other chats load older pages… | done | line 465 |
| Gone if the message was deleted meanwhile. | missing | line 510 |
| Phone: the message the message box is editing (gone if it was deleted meanwhile). | missing | line 513 |
| While reacting to a message (or its menu is open), it stays highlighted and the others don't react to hovering. | partial | line 586 |
| The message being replied to stays highlighted until the reply is sent or cancelled. | partial | line 589 |
| The message as it is now (an edit while it's open shows at once). | partial | line 792 |

### `components/SearchDatePicker.jsx`

**done** · 68 lines · The calendar before: and after: open under the search box (MessageSearch): a month, Monday first (as the events calendar), 'day' (a Date: the typed date, or where the arrow keys or the month buttons moved to) marked and today outlined.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `utils/eventCalendar.js`

Native: `app/src/talk/search.rs`, `days.rs`, `client/src/search_box.rs`. `node native/compare/search.mjs <folder> all`.

Verify: `node e2e/search.mjs`; no test of its own; through `src/components/Dm.test.jsx`, `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button “Previous month” | 30 | done | by hand |
| mousedown, click | button “Next month” | 34 | done | by hand |
| mousedown | button `.classes` | 51 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The same day of another month (or its last, if shorter). | done | line 20 |

### `components/MessageSearch.jsx`

**done** · 463 lines · What each filter takes (the has: values are what's typed, so they stay as they are).

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/MessageList.jsx`, `utils/searchQuery.js`, `components/SearchDatePicker.jsx`

Native: `app/src/talk/search.rs`, `days.rs`, `client/src/search_box.rs`. `node native/compare/search.mjs <folder> all`, `node native/compare/guild-search.mjs <folder> all`.

Verify: `node e2e/dmsearch.mjs`, `node e2e/search.mjs`, `node e2e/dmheader.mjs`, `node e2e/pins.mjs`; no test of its own; through `src/components/Dm.test.jsx`, `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change, select, keydown, focus, blur | search `.guild-search-input` | 269 | done | dmsearch.mjs |
| mousedown, click | button “Clear search” | 285 | done | by hand |
| mousedown, mouseenter | div `.emoji-suggestion` | 307 | done | by hand |
| click | button “Close search” | 342 | n/a (phone) | by hand |
| click | button “Close” | 350 | done | by hand |
| click | button `.btn` | 361 | done | by hand |
| click | button “Jump” | 399 | done | dmsearch.mjs |
| click | button “Load more” | 430 | done | dmsearch.mjs |
| click | button “Search” | 440 | n/a (phone) | dmsearch.mjs |
| key | `ArrowDown` |  | done | by hand |
| key | `Tab` |  | done | by hand |
| key | `Enter` |  | done | by hand |
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A search box and its results, Discord's: words plus the filters in 'keys' (from:, mentions:, in:, has:, before:, after:; utils/searchQuery.js), with suggestions for them while… | done | line 29 |
| Mobile: the full-screen panel is open (with or without results). | n/a (phone) | line 72 |
| Messages read so far by a search that reads history first (null: not reading). | done | line 79 |
| before:/after:'s calendar: the day it shows follows what's typed once that's a date, and the arrow keys and month buttons move it. | done | line 93 |
| Something else to search: start again. | done | line 104 |
| Runs 'search' (first page), and again whenever it changes. | done | line 113 |
| After a pick, the caret goes after what it wrote (once the new text is in the box). | done | line 173 |
| Enter searches once the word is already what the highlighted suggestion would write. | done | line 198 |
| The calendar's keys: up and down a week, left and right a day (in an empty value: otherwise they move the caret), Tab writes the day shown, and so does Enter unless what's typed… | done | line 222 |
| Desktop: a click elsewhere (not in the box, the results or a dialog) closes the results. | done | line 252 |

### `components/ChatSearch.jsx`

**done** · 38 lines · Searching a DM, group DM or your notes, which only this device can read: the chat hook's 'searchMessages' (services/searchIndex.js) reads and keeps an encrypted copy of the history first, showing how far it's got.

Needs: `i18n/index.js`, `utils/messageSearch.js`, `components/MessageSearch.jsx`

Native: `app/src/talk/search.rs`, `days.rs`, `client/src/search_box.rs`. `node native/compare/search.mjs <folder> all`.

Verify: no test of its own; through `src/components/Dm.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Pages are counted from the start each time (the device's copy is read again, not the server). | done | line 14 |

## Phase 9: Voice and calls

LiveKit, the microphone chain, screen sharing, Watch Together, DM and group calls. Needs phases 1, 2, 3, 5, 7.

### `voice/voiceChain.js`

**done** · 79 lines · The microphone's processing chain, as a LiveKit audio processor: the mic (already through the browser's echo cancellation and gain control) → each stage in turn → what's sent.

Native: `sound/src/chain.rs`, `app/src/calling/microphone.rs`; `app/tests/calling.rs`.

Verify: `npx vitest run src/voice/voiceChain.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| createVoiceChain > passes the mic straight through with no stages | done | unit |
| createVoiceChain > runs the mic through each stage in order | done | unit |
| createVoiceChain > rebuilds on restart without being given the AudioContext again (LiveKit does that) | n/a | unit |
| LiveKit only passes the AudioContext to init, not to restart (after an unmute, when the mic was released, or a mic change). | n/a | line 16 |

### `voice/noise/frames.js`

**done** · 41 lines · Audio worklets get 128 samples at a time; RNNoise and DeepFilterNet work on frames of 480 (10 ms at 48 kHz).

Native: `sound/src/microphone.rs` takes whole frames from a ring buffer.

Verify: no test of its own; through `src/voice/noise/noise.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

### `voice/noise/rnnoise.js`

**done** · 71 lines · RNNoise (Xiph's small recurrent network) from @sapphi-red/web-noise-suppressor's build of it (Shiguredo's, with and without SIMD), driven directly: the package's own worklet throws away the speech probability RNNoise gives each frame, which the gate needs.

Native: `sound/src/noise.rs` (`vectors/sound.mjs`).

Verify: no test of its own; through `src/voice/noise/noise.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

### `voice/noise/voiceWorklet.js`

**done** · 75 lines · The voice worklet (AudioWorklet, loaded by noiseStages.js): RNNoise on every 10 ms frame, whose denoised audio is sent when noise suppression is Standard (otherwise the frame goes on as it came, and RNNoise only says whether it's speech), then the gate (gate.js).

Native: `sound/src/chain.rs` (`vectors/sound.mjs`).

Needs: `voice/noise/gate.js`, `voice/noise/frames.js`, `voice/noise/rnnoise.js`

Verify: no test of its own; through `src/voice/noise/noise.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Without it the audio passes straight through. | n/a (built in, always there) | line 25 |

### `voice/noise/workletPolyfills.js`

**n/a** · 38 lines · What DeepFilterNet's wasm-bindgen glue (deepfilter/df.js) needs that an AudioWorklet's scope lacks: TextDecoder/TextEncoder (made at load; only for error messages) and crypto.getRandomValues (getrandom, for hash table seeds inside the model runtime: nothing secret, so Math.random will do).

Native: no worklet, no WebAssembly.

Verify: no test of its own; through `src/voice/noise/noise.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

### `voice/noise/deepFilterWorklet.js`

**done** · 86 lines · DeepFilterNet 3 as an AudioWorklet (the "Strong" noise suppression; loaded by noiseStages.js): its own WebAssembly build (deepfilter/, see scripts/build-deepfilternet.sh), model included, on 10 ms frames at 48 kHz.

Native: `sound/src/noise.rs` and `chain.rs` (`vectors/sound.mjs`). RNNoise covers while it loads, or if it can't.

Needs: `voice/noise/frames.js`, `voice/noise/workletPolyfills.js`

Verify: no test of its own; through `src/voice/noise/noise.test.js`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Too slow: frames taking over 80% of their own length on average, for three windows of a second running. | done | line 17 |
| Without it the audio passes straight through. | done | line 58 |

### `voice/noise/noiseStages.js`

**partial** · 179 lines · Noise suppression and the gate as a voice chain stage (voiceChain.js), on this device, with nothing sent anywhere: RNNoise and the gate in one worklet (voiceWorklet.js), and before it DeepFilterNet (deepFilterWorklet.js) when noise suppression is Strong.

Native: `sound/src/chain.rs`.

Needs: `utils/presence.js`, `voice/audioSettings.js`, `voice/noise/voiceWorklet.js`, `voice/noise/deepFilterWorklet.js`

Verify: `npx vitest run src/voice/noise/noise.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| createReblocker > passes audio through in frames, one frame late, for any block size | done | unit |
| frameDb > measures loudness in dBFS | done | unit |
| createGate > stays shut without speech, and opens a frame before it starts | done | unit |
| createGate > ignores a single frame that sounds like speech (a key click) | done | unit |
| createGate > holds on after speech, then fades out | done | unit |
| createGate > keeps open on weaker speech once open, but needs a clear start | done | unit |
| createGate > opens on loudness when set by hand, or never shuts at the bottom | done | unit |
| createRnnoise (the real WebAssembly) > keeps the gate shut for key clicks and open for a voice | done | unit |
| createRnnoise (the real WebAssembly) > quietens a fan and leaves a voice | done | unit |
| Whether this device can do Standard (RNNoise) and Strong (DeepFilterNet: computers only, for the processor time, battery and download). | n/a (an installed app always can) | line 33 |
| Set when DeepFilterNet couldn't keep up on this device (it then steps aside for RNNoise until the page reloads); Settings says so. | partial (`strong_is_too_slow`; not in Settings yet) | line 38 |
| The gate's settings reach every running voice worklet at once (no rebuild). | done | line 77 |
| The stage: 'voiceProcessingStage(context, { settings, onLevel })'. | done | line 120 |
| RNNoise denoises for Standard, and for Strong when DeepFilterNet isn't there. | done | line 142 |

### `voice/gameCapture.js`

**partial** · 106 lines · Game capture's page side (the desktop app on Windows; see Game capture in docs/desktop-and-site.md): the app hooks the game and hands this page each frame it draws, as a GPU texture (desktop.gameCapture, electron/preload.js).

Native: `screen/src/windows/game.rs`, `told.rs`, `sharing.rs`. `cargo test -p voicaw-screen` (on Windows with a game of its own, if `VOICAW_GAME_CAPTURE` is set). Not yet tried with a real game.

Verify: `npx vitest run src/voice/gameCapture.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| game capture frames (voice/gameCapture.js) > starts the app's capture and writes each frame into a video track | partial (not tried with a real game) | unit |
| game capture frames (voice/gameCapture.js) > drops frames rather than queueing them while the track is behind | partial (not tried with a real game) | unit |
| game capture frames (voice/gameCapture.js) > rejects with the app's reason, letting everything go | partial (not tried with a real game) | unit |
| game capture frames (voice/gameCapture.js) > hears its own capture's end and resizes, not another one's | partial (not tried with a real game) | unit |
| game capture frames (voice/gameCapture.js) > stop() stops the app's capture once | partial (not tried with a real game) | unit |
| game capture sizes and messages > scales LiveKit's layers down to the chosen resolution, never up | partial (not tried with a real game) | unit |
| game capture sizes and messages > picks what to tell the sharer from the reason | done | unit |
| Starts capturing the game whose window is 'hwnd' at up to 'fps' frames a second. | partial (not tried with a real game) | line 11 |
| The encodings for game frames 'nativeHeight' high when the sharer chose 'targetHeight' (Infinity for Source): LiveKit lays a screen share's layers out at the track's own size (the… | partial (not tried with a real game) | line 86 |
| What to tell the sharer when the game couldn't be captured and its window is shared instead (a translation key, under voice.errors). | partial (not tried with a real game) | line 98 |

### `voice/speaking.js`

**partial** · 134 lines · Who's talking, measured on this device: the green ring follows each voice as it's heard, rather than waiting for LiveKit's active speakers (the server sends those a few times a second, smoothed, so the ring came and went most of a second late).

Native: `Speaking` in `call/src/speaking.rs`. `cargo test -p voicaw-call`. No page shows it yet (E2)

Verify: `npx vitest run src/voice/speaking.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| dbOf > measures loudness in dB | partial | unit |
| createSpeakingState > turns on at once and off after the hold | partial | unit |
| createSpeakingMeters > reports who is talking as soon as they are heard, and only on changes | partial | unit |
| createSpeakingMeters > follows a replaced track and skips voices without one | n/a (browser) | unit |
| createSpeakingMeters > counts a voice without a track as silent when asked to | n/a (browser) | unit |
| createSpeakingMeters > measures nothing while the AudioContext is not running | n/a (browser) | unit |
| createSpeakingMeters > forgets a removed voice | partial | unit |
| whoIsSpeaking > uses LiveKit only for voices that are not measured | n/a (browser) | unit |
| The meters. 'context()' gives the AudioContext to measure in (or null); 'onChange()' is called when who's talking, or who can be measured, changes. | n/a (browser) | line 33 |
| Everyone talking: the measured voices, and LiveKit's speakers among those we can't measure. | n/a (browser) | line 125 |

### `voice/pushToTalk.js`

**partial** · 159 lines · Push to talk (Settings → Voice & video, Input mode), like Discord's: the microphone is only sent while the chosen key or mouse button is held, and for the release delay after it's let go (so the last word isn't cut off).

Native: `app/src/calling`, `sound/src/chain.rs`, `desktop/src/keyboard.rs`; `app/tests/calling.rs`, `node native/compare/calling.mjs`.

Needs: `voice/pushToTalkKeys.js`, `voice/audioSettings.js`

Verify: `npx vitest run src/voice/pushToTalk.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `keydown` on target |  | n/a (`desktop/src/keyboard.rs` hears it, whatever has the keyboard) | unit |
| listens | `keyup` on target |  | n/a (`desktop/src/keyboard.rs` hears it, whatever has the keyboard) | unit |
| listens | `mousedown` on target |  | n/a (`desktop/src/keyboard.rs` hears it, whatever has the keyboard) | unit |
| listens | `mouseup` on target |  | n/a (`desktop/src/keyboard.rs` hears it, whatever has the keyboard) | unit |
| listens | `blur` on target |  | n/a (`desktop/src/keyboard.rs` hears it, whatever has the keyboard) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| push to talk (pushToTalk.js) > always sends with voice activity, only while held with push to talk | done | unit |
| push to talk (pushToTalk.js) > keeps sending for the release delay, and a new press inside it carries on | done | unit |
| push to talk (pushToTalk.js) > talks while any source is held | done | unit |
| push to talk (pushToTalk.js) > silences the chain stage until held, and opens it with voice activity again | done | unit |
| push to talk (pushToTalk.js) > starts a stage built while held open | done | unit |
| push to talk (pushToTalk.js) > tells listeners when talking starts and stops | done | unit |
| push to talk (pushToTalk.js) > follows the chosen key and mouse button in the page, only with push to talk on | done | unit |
| push to talk (pushToTalk.js) > lets go when the key changes | done | unit |
| push to talk keys (pushToTalkKeys.js) > takes keys and side buttons, not ones the app needs | done | unit |
| push to talk keys (pushToTalkKeys.js) > has the same keys as the desktop app's hook | done | unit |
| push to talk keys (pushToTalkKeys.js) > names every key | missing | unit |
| Whether the desktop app hears the key in other apps: 'on', 'failed' (the system wouldn't let it: macOS without Accessibility, no X11), or null (not asked: not in voice, or a… | missing | line 32 |
| A voice chain stage (voiceChain.js), last: silent unless sending. | missing | line 77 |
| While Settings records a new key, the old one doesn't talk. | missing | line 115 |
| The key (or mouse button) in this page, while it has focus: listened for from the start, and acted on only with push to talk on. | missing | line 122 |

### `voice/rejoin.js`

**done** · 45 lines · When a lost voice channel connection is joined again (voiceClient.js).

Native: `client/src/calls/channel.rs`, `app/src/calling/room.rs`. `cargo test -p voicaw-client calls::`, `node native/compare/voice-channel.mjs`.

Verify: `npx vitest run src/voice/rejoin.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| shouldRejoin > rejoins after a lost connection | done | unit |
| shouldRejoin > stays out when leaving was meant | done | unit |
| rejoinDelay > tries at once, then backs off to 10 s | done | unit |
| joinRefused > gives up when the API refuses | done | unit |
| joinRefused > keeps trying without an answer or on a passing error | done | unit |
| A phone back from the background after longer than this: its connection is most likely gone (LiveKit's server lets go after ~20 s), so rejoin at once rather than wait for LiveKit… | n/a (phone) | line 11 |
| Milliseconds before rejoin attempt number 'tries' (0 first). | done | line 18 |
| LiveKit's DisconnectReason numbers (@livekit/protocol) that mean we were meant to be out: we left, joined from another device, were removed (lost permission, kicked, moved to… | done | line 23 |
| The API said no to a new token (no longer allowed, channel gone, voice off): stop trying. | done | line 38 |

### `voice/processStreamSound.js`

**partial** · 79 lines · A screen share's sound in the desktop app on Windows (soundFrom 'process'): the app records it with Windows' per-process loopback, without Voicaw's own sound (electron/processSound.js), and hands its PCM over a piece at a time; here it becomes a MediaStreamTrack (a MediaStreamTrackGenerator fed AudioData) to publish as the share's sound.

Native: `Others` in `voicaw-sound` (`sound/src/others.rs`, `wasapi.rs`), `app/src/calling/screen.rs`. `cargo test -p voicaw-sound`, `node native/compare/screen.mjs`. On Windows it's tried by GitHub, not yet in a call.

Verify: `npx vitest run src/voice/processStreamSound.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| a screen share\'s sound recorded by the desktop app on Windows (processStreamSound.js) > turns the app's PCM into an audio track, keeping time | done | unit |
| a screen share\'s sound recorded by the desktop app on Windows (processStreamSound.js) > ends when the recording ends by itself, or once the track is stopped | partial (it falls silent) | unit |
| a screen share\'s sound recorded by the desktop app on Windows (processStreamSound.js) > fails with the app's code, leaving nothing running | done | unit |
| Resolves to { track, stop } once the sound is coming; throws if it can't start (with the app's 'code'). | done | line 6 |
| what came before start() resolved | n/a (browser) | line 20 |

### `voice/voiceClient.js`

**partial** · 1645 lines · This device's voice connection (one at a time, like Discord): a voice channel or a DM call, the microphone, mute and deafen, and who's talking.

Needs: `i18n/index.js`, `utils/presence.js`, `utils/android.js`, `utils/errors.js`, `utils/desktop.js`, `voice/deviceStreamSound.js`, `voice/audioSettings.js`, `sounds/sounds.js`, `utils/ws-client.js`, `services/voiceService.js`, `voice/voiceChain.js`, `voice/noise/noiseStages.js` and 11 more

Native: `native/call`, `client/src/calls/channel.rs` for being in a voice channel, and `app/src/calling` for the microphone, playing the others and doing what's ordered; `cargo test -p voicaw-call`, `app/tests/calling.rs`, `cargo test -p voicaw-client calls::`, `node native/compare/voice-channel.mjs`. The rest comes with E3 and E5

Verify: `npx vitest run src/voice/voiceClient.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `visibilitychange` on document |  | n/a (browser) | unit |
| listens | `online` on window |  | done (once the server answers again) | by hand |
| listens | `pagehide` on window |  | n/a (browser) | unit |
| listens | `pageshow` on window |  | n/a (browser) | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| voiceClient mute and deafen > a mute while the microphone is still being captured is never lost | done | unit |
| voiceClient mute and deafen > deafening while the microphone is still being captured keeps it off | done | unit |
| voiceClient mute and deafen > mute and unmute quickly in turn end in the last one | done | unit |
| voiceClient mute and deafen > the mic test mutes and deafens until it ends, then puts both back | missing | unit |
| voiceClient mute and deafen > after the mic test, someone already muted stays muted | missing | unit |
| voiceClient mute and deafen > deafened, a voice stays silent when LiveKit rebuilds its audio | done | unit |
| voiceClient mute and deafen > a stream’s sound follows the stream’s volume, the microphone the person’s | done | unit |
| voiceClient mute and deafen > without Web Audio, a stream at 0 has its element muted | n/a (browser) | unit |
| voiceClient mute and deafen > starts an interrupted audio context again when the page is back | n/a (browser) | unit |
| voiceClient channel settings > sends the microphone at the channel's bitrate, and follows a change | done | unit |
| voiceClient channel settings > joins the channel again (a new token, another server) when it moves to another region | done | unit |
| voiceClient channel settings > joins the channel an administrator moved it to, only from the channel it was in | done | unit |
| voiceClient speakers > keeps voices on the system default, whatever device LiveKit resolves it to | done | unit |
| voiceClient speakers > plays on the chosen speakers, and goes back to the default when that is chosen | done | unit |
| voiceClient screen share quality > shares at this device's quality, brought down to the server's cap | done | unit |
| voiceClient screen share quality > on Windows, shares the sound the app records itself, never getDisplayMedia's | partial (tried by GitHub, not yet in a call) | unit |
| voiceClient screen share quality > shares a game: its window first, then its own frames swapped in at the chosen resolution | missing | unit |
| voiceClient screen share quality > keeps sharing the window, and says why, when the game can't be captured | missing | unit |
| voiceClient screen share quality > stops the game capture with the share, and drops one that comes too late | partial (not tried with a real game) | unit |
| voiceClient screen share quality > lists who's in the room, you first, as people come and go | partial (known, not shown yet) | unit |
| voiceClient screen share quality > says whose stream you watch, and lists the others watching each stream | done | unit |
| voiceClient screen share quality > in a call, never plays a track that isn't end-to-end encrypted, and ends the call | done | unit |
| voiceClient screen share quality > asks for the copy of the watched stream that Stream quality picks | done | unit |
| voiceClient camera > switches a phone's camera between front and back, and keeps the choice until leaving | n/a (phone) | unit |
| voiceClient camera > focuses a camera until it is turned off, or its owner leaves, but not while it is paused | done | unit |
| voiceClient camera > does not focus a camera that is not there, and forgets the focus on leaving | done | unit |
| voiceClient camera > keeps a watched stream through a focus, and watching one brings it back | done | unit |
| voiceClient camera > keeps downloading a camera shown in a pop-out window while the page is hidden | missing | unit |
| voiceClient camera > keeps a camera moving from one place to another subscribed, and lets go of one no longer shown | partial (written, not measured) | unit |
| voiceClient camera > never asks for more of a camera than 360p on Data saver | done | unit |
| voiceClient camera > keeps the screen on while the camera is on and shown | missing | unit |
| voiceClient camera > pauses a phone's camera while the page is hidden, rather than leaving it frozen | n/a (phone) | unit |
| voiceClient camera > turns a phone's camera off when it can't come back | n/a (phone) | unit |
| voiceClient camera > keeps a computer's camera going while the page is hidden | missing | unit |
| voiceClient camera > goes back to the camera it had when the other one fails | missing | unit |
| voiceClient lost connections > the Android app rejoins at once with the screen off, and brings the camera back when shown | n/a (phone) | unit |
| voiceClient lost connections > a phone browser waits until it is shown, and still rejoins after a long time away | n/a (phone) | unit |
| voiceClient lost connections > a computer rejoins at once while hidden | done | unit |
| voiceClient on an Android phone browser with the screen off > holds the microphone while muted or deafened in voice, and lets it go otherwise | n/a (phone) | unit |
| voiceClient on an Android phone browser with the screen off > a phone browser keeps the screen on while in voice and shown | n/a (phone) | unit |
| voiceClient on an Android phone browser with the screen off > a computer and the Android app leave the screen alone without a camera | n/a (phone) | unit |
| voiceClient on an Android phone browser with the screen off > never holds it elsewhere | n/a (phone) | unit |
| voiceClient after the browser threw the page away > remembers the channel while in it, and forgets it on leaving | n/a (browser) | unit |
| voiceClient after the browser threw the page away > joins the remembered channel again on the next load, once | n/a (browser) | unit |
| voiceClient after the browser threw the page away > not after RESUME\_WITHIN\_MS | n/a (browser) | unit |
| voiceClient after the browser threw the page away > forgets it when the page is closed or reloaded on purpose | n/a (browser) | unit |
| status: 'idle' \| 'connecting' \| 'connected' \| 'reconnecting'. | done | line 95 |
| An Android phone browser holds the microphone open while you're in voice but muted or deafened, so it keeps the page running with the screen off (holdMicrophone.js). | n/a (phone) | line 160 |
| Rooms that finished joining: a Disconnected before that is a failed join, which connect() handles (LiveKit emits one for it too). | done | line 179 |
| Each remote audio track's &lt;audio> element. | n/a (`calling/mix.rs` plays them together) | line 186 |
| Who's talking: the meters (speaking.js), the AudioContext they measure in where voices don't play through 'playback', and LiveKit's active speakers (user ids). | done | line 191 |
| It always plays where Settings → Voice & video says, whatever LiveKit asks for: LiveKit turns "default" into whichever device is the default at that moment and sets that, which… | done | line 201 |
| iOS interrupts the context (a phone call, Siri, another app) and may leave it stopped: started again when the page is back, or every voice would stay silent. | n/a (iOS) | line 220 |
| Microphones always; a screen share and its sound only while we watch that person; a camera only while it's shown on screen, somewhere that isn't hidden (a pop-out window still… | partial | line 246 |
| In a call everything must be end-to-end encrypted: LiveKit decides from what the server says whether a participant's frames get decrypted, so a server announcing a track as… | done | line 250 |
| While in a call: what to do about a track that isn't encrypted (joinCall's 'onUnencrypted'). | done | line 264 |
| After this sync: the handler leaves the room. | done | line 271 |
| Asks LiveKit for the copy of the watched stream this device's Stream quality picks (streamViewSettings.js): at most the full size ('auto', LiveKit's server still moving to the… | partial | line 289 |
| LiveKit only takes it for a publication we've asked for. | partial | line 295 |
| Data saver (streamViewSettings.js) never asks for more of a camera than its middle layer. | done | line 315 |
| Plays the camera's track (when there is one) in every element showing it. | done | line 337 |
| A camera that stops being shown is let go a moment later: it may only be moving (a tile to the stage, the page to the corner), where it should carry on without a blink. | partial (written, not measured) | line 346 |
| Shows 'identity''s camera (yours too) in 'element', a &lt;video>: it's downloaded while at least one element shows it. | done | line 356 |
| Yours is on while it's published, paused (muted while the page is hidden) or not. | missing | line 398 |
| A focused camera that's gone (turned off, or they left) ends the focus; one that's only paused doesn't: it comes back. | done | line 400 |
| While your camera is on and the page is shown, the screen is kept on (keepScreenOn), so a phone doesn't time out and go to sleep in the middle of a video, as video calls do. | missing | line 408 |
| The video track of 'identity''s screen share, once there (yours is local). | missing | line 430 |
| Who watches each live stream in 'streams', from the others' 'watching' attributes (set by the server, see reportWatching). | done | line 439 |
| What we last told the server we watch, for which LiveKit session (a rejoin is a new one, without the attribute). | done | line 457 |
| Tells the server whose stream this device watches (not our own preview), once per change. | done | line 461 |
| Everything that changes the microphone runs one at a time, each reading the state when its turn comes. | done | line 539 |
| Our chain goes on once per track (LiveKit keeps it through mute and mic changes). | done | line 564 |
| Always asked, even with nothing published: LiveKit waits for a publish (or its republish after a reconnect) that's under way, then mutes it. | done | line 574 |
| No microphone, or not allowed: stay in the channel, muted. | done | line 580 |
| Push to talk: its key works anywhere in the page, and a sound says when it starts and stops sending (only when that's heard: in voice, allowed to speak and not muted). | partial (without its sounds yet) | line 594 |
| A device plugged in or out while voices play: the chosen speakers may be back. | missing | line 603 |
| Voice settings changed (Settings → Voice & video): a new microphone or processing means capturing it again (or, while muted, dropping the track so unmuting captures it afresh). | done | line 615 |
| Deafen, the output volume and each person's volume (their stream's volume for a screen share's sound), on every voice we receive. | done | line 645 |
| Through Web Audio, each voice's volume (deafen's 0 included) is a gain of our own that LiveKit puts in front of its own one (a "plugin"), not LiveKit's: LiveKit only re-applies a… | n/a (browser) | line 658 |
| Media elements only (Web Audio keeps them muted itself). | n/a (browser) | line 680 |
| Our own voice as it's sent (LiveKit's track is the processed one, after the gate); with the microphone off, we aren't talking (without waiting for LiveKit to say so). | done | line 704 |
| (Re)published (LiveKit republishes after a reconnect): still as mute and deafen say. | partial | line 750 |
| Also when the browser's own "Stop sharing" ended it. | done | line 753 |
| (Not asked for, see wants; never attached either way.) | partial | line 763 |
| SignalReconnecting: only the signalling connection is being resumed (the audio may still flow), as after a phone's app comes back from the background. | done | line 796 |
| LiveKit's end-to-end encryption with 'key' (32 bytes): every audio and video frame is encrypted in a worker before it leaves, so LiveKit only forwards ciphertext. | done | line 844 |
| Connects to a room: 'target' is what the snapshot says we're in, 'getToken()' resolves to { url, token }, 'e2eeKey' (calls) turns on end-to-end encryption. | done | line 854 |
| Only a chosen device: given "default", LiveKit would pin the device that's the default now (see newPlaybackContext). | n/a (browser) | line 883 |
| Subscriptions are ours (syncSubscriptions): screen shares only while watched. | partial | line 893 |
| A lost channel connection rejoined: the camera comes back on if it was (on a phone with the screen off, once it's back: Android refuses a camera in the background). | partial (written, not tried) | line 920 |
| Joins a voice channel (leaving any other, or a call). | done | line 935 |
| Joins a DM call's room (callClient.js has the token, the server's screen share limit and the call's key). | partial (without the limit for screens) | line 945 |
| The voice channel's bitrate changed: the microphone goes out at it from now on (its sender's limit; LiveKit's server allows Opus up to 510 kbps), and when published again. | done | line 953 |
| The server says our voice channel's settings changed ('guild\_voice\_channel'): its bitrate, or it moved to another region, whose server we join instead (with a new token). | done | line 971 |
| An administrator moved us ('guild\_voice\_move') from our voice channel into another: this device joins it, if it's the one in that channel (the others ignore it). | done | line 982 |
| LiveKit retrying a voice channel connection: after TAKE\_OVER\_AFTER\_MS we rejoin instead. | done | line 1020 |
| Phone browsers stop a hidden page's microphone and connection (iOS freezes it), so a rejoin waits until it's shown again. | n/a (phone) | line 1047 |
| visibilitychange tries again | n/a (phone) | line 1073 |
| Back in view (or back online): rejoin now. | done | line 1104 |
| A page the browser threw away while you were in a voice channel (a phone's browser short of memory with the screen off, or Chrome discarding a background tab; iOS kills a… | n/a (browser) | line 1134 |
| after pagehide: nothing is remembered any more | n/a (browser) | line 1144 |
| No sessionStorage: not resumed, then. | n/a (browser) | line 1155 |
| Joins the voice channel this tab was in when the browser threw the page away (above), once, if that was within RESUME\_WITHIN\_MS. | n/a (browser) | line 1159 |
| kept in the back/forward cache: still this page | n/a (browser) | line 1177 |
| Going into the background is when a page gets thrown away: note when, for RESUME\_WITHIN\_MS. | n/a (browser) | line 1191 |
| While the microphone test runs (Settings → Voice & video) you're muted and deafened, so a call doesn't hear the test or play over it: what mute and deafen were before, put back… | missing | line 1204 |
| Unmuting while deafened undeafens too (like Discord). | done | line 1235 |
| After the browser refused to play sound without a click: call from one. | n/a (browser) | line 1248 |
| A screen's sound never includes Voicaw's own (the call's voices, our sounds), like Discord: restrictOwnAudio (Chromium 140+, Windows and macOS) leaves it out of system sound. | done | line 1262 |
| Shares your screen (a voice channel, with Video). | missing | line 1269 |
| The share's sound recorded by the desktop app, published beside the screen as its sound: on Linux ('device', deviceStreamSound.js) the app's microphone of every other program's… | done | line 1306 |
| the MediaStreamTrack while shared | missing | line 1311 |
| Game capture (voice/gameCapture.js; Game capture in docs/desktop-and-site.md): a game in exclusive full screen never reaches the desktop, so its window's capture shows a frozen… | partial (not tried with a real game) | line 1358 |
| Ours, not LiveKit's (true): it won't stop it or try to capture it again itself. | partial (not tried with a real game) | line 1397 |
| LiveKit set the encodings for the frames' own size: keep the chosen resolution instead. | missing | line 1410 |
| Can this browser share a screen at all? (Phones' browsers can't; they can still watch.) | missing | line 1452 |
| Shows 'identity''s stream on this device (null: stop watching). | done | line 1457 |
| The name 'identity' joined with (from their token), for places drawn without a member list (the corner, a pop-out window): their profile may not have reached this device. | done | line 1467 |
| Your camera: on while 'cameraWanted' (kept through a rejoin of a lost connection, not past leaving). | partial (a rejoin not tried) | line 1500 |
| A phone's other camera (front ↔ back) while yours is on: the same track, restarted on the other one (the old one is let go first, as phones open one camera at a time), so it isn't… | n/a (phone) | line 1544 |
| Back to the one we had, so the camera isn't left stopped. | missing | line 1566 |
| A phone gets no frames from its camera while the page is hidden (the screen off, another app in front: Android's WebView and phone browsers stop it), so others would see your last… | n/a (phone) | line 1573 |
| A phone that rejoined with the screen off (the Android app) left its camera for later (cameraWaitsForView): it comes back on once the app is shown. | n/a (phone) | line 1601 |
| A camera chosen in Settings → Voice & video while yours is on: switch to it. | partial (written, choosing one comes with E5) | line 1615 |
| Back from the background: cameras shown on screen are downloaded again (and not while hidden), your camera comes back on a phone and the screen is kept on again. | missing | line 1635 |

### `voice/callClient.js`

**partial** · 536 lines · DM and group DM voice calls: ringing, being rung, answering or joining, declining and hanging up (server/calls.js).

Needs: `i18n/index.js`, `utils/android.js`, `utils/errors.js`, `sounds/sounds.js`, `utils/catchUp.js`, `services/pushService.js`, `utils/ws-client.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/contactKeys.js`, `services/groupCrypto.js`, `services/groupKeys.js` and 3 more

Native: `client/src/calls`, `client/src/chat/calling.rs`, `app/src/calling`. `cargo test -p voicaw-client calls::`, `node native/compare/calling.mjs`, `compare/groupCalls.mjs`. Answering and declining from a notification come with E6.

Verify: `npx vitest run src/voice/callClient.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| callClient > sends an encrypted key that the person called opens to the same key | done | unit |
| callClient > never rings again for a call it answered (a recording of it, replayed by the server) | done | unit |
| callClient > won't call someone whose key changed | done | unit |
| callClient > stops ringing when another of my devices answers | done | unit |
| callClient > times the call by this device's clock, even when it's behind the server's | done | unit |
| callClient > tells the caller why it ended, after leaving | done | unit |
| callClient > hangs up | done | unit |
| catching up with the server > shows a call that started while it was asleep | done | unit |
| catching up with the server > drops a ringing call that ended while it was asleep | done | unit |
| catching up with the server > keeps a call still ringing | done | unit |
| catching up with the server > doesn't drop a call that started while it was asking | done | unit |
| catching up with the server > doesn't bring back a call declined while it was asking | done | unit |
| catching up with the server > declines from a notification the call ringing here, or one this page hasn't heard of | missing | unit |
| catching up with the server > moves the caller on when the call was answered while asleep | done | unit |
| catching up with the server > leaves a call the server forgot while still in its room (an API restart) | done | unit |
| catching up with the server > ends a call that has gone, room and all | done | unit |
| catching up with the server > checks at once when the call's room closes, without waiting for the app to come back | done | unit |
| catching up with the server > doesn't end a call still being placed | done | unit |
| Answer on the notification > answers a call this page never heard of, asking the server | missing | unit |
| Answer on the notification > keeps trying while the server is out of reach | missing | unit |
| Answer on the notification > says so when the call has already ended | missing | unit |
| Answer on the notification > does nothing more for a call already being answered | missing | unit |
| answering going wrong > doesn't hang up a call another device answered first | done | unit |
| answering going wrong > leaves the call when its room can't be joined | done | unit |
| answering going wrong > stays in the call when joining was only overtaken | done | unit |
| group calls > joins with the key the caller signed, made for the members there are now | done | unit |
| group calls > still joins after someone was added (they never had the key) | done | unit |
| group calls > won't join a call whose key someone who has left the group holds | done | unit |
| group calls > won't join a call from someone who isn't in the group now | done | unit |
| group calls > leaves when someone leaves or is removed from the group during the call, not when someone joins | done | unit |
| group calls > doesn't bring back a call that has ended from a group fetched before that | done | unit |
| group calls > hangs up and says why when someone sends audio or video that isn't encrypted | done | unit |
| Calls this page is done with (declined, ended, failed): an answer from the server sent before that doesn't bring one back. | done | line 61 |
| Calls the server said have ended ('call\_end'): a group's details fetched before that (as the group page does when its members change, often just as a call ends) don't bring one… | done | line 64 |
| 1:1 calls this device has answered (their ids, the newest last), kept across reloads: a call's key is bound to its id (callKeyContext), and nothing else makes an id single-use, so… | done | line 68 |
| Storage blocked: only this page remembers ('finished'). | done | line 93 |
| How long Answer on a notification keeps trying while the server can't be reached (the phone may be just waking up), and how often. | missing | line 97 |
| The DM conversation key with 'peer' (a user row with their public keys), from the key this device has pinned for them (checked like opening the chat does). | done | line 131 |
| Why a call failed: this device's own reasons (a changed key) are already in words; the fallback ('calls.errors.\*') only stands in for a refusal the server gave no reason for. | done | line 149 |
| a call already answered here, again | done | line 173 |
| The Android app rings itself, from the call's push (one ringtone, also when closed). | n/a (phone) | line 176 |
| Ringing here, but not any more: declined or joined on another device, or it rang out. | done | line 183 |
| After leaving (which clears the voice bar's message). | done | line 212 |
| The server doesn't have it. Over, unless it's a call whose room we're still in (an API restart forgets calls, and people keep talking) or one still being placed (ringing, not in… | done | line 233 |
| Catches up with the server. Events only reach an open socket, and a phone's page is often asleep with a dead one: a call can start, be answered or end without this page hearing of… | done | line 240 |
| A call that appeared after asking: the answer may not know it yet. | done | line 248 |
| Called by Layout once logged in (and with null on logout): listens for calls, picks up one already ringing (the app was opened from the call's notification), and checks again… | done | line 259 |
| Out of the call's room without hanging up (the others hung up and it closed, with the call's end not reaching a dead socket, or the connection went): is the call still on? | done | line 274 |
| Resolves when the call changes, or after 'ms'. | done | line 291 |
| Answer on the phone's notification, for 'callId'. | missing | line 304 |
| Into the call's room. If that fails (voiceClient says why in the voice bar), this device leaves the call rather than showing it going on with nothing connected and the others… | done | line 333 |
| Leaves call 'id' (if it's still this device's) and says why ('reason', a translation key): something about it can't be trusted. | done | line 342 |
| Someone left the group (or was removed) during its call: they still have the call's key, so the call isn't private any more and this device leaves it (the next call has a new key). | done | line 350 |
| A group's call as the server gave it with the group (GET /group-dms/:id), so the group shows it even if it started before this page loaded. | done | line 365 |
| Only from someone in the group now, with a key nobody who has left holds (the server could otherwise bring back an old call, or one a removed member made). | done | line 402 |
| Starts a call in a group (or joins the one already going). | done | line 426 |
| Joins a group's call from its page (not rung, or rung earlier). | done | line 469 |
| Hanging up only if this device answered: the server may have refused because another of this person's devices did, and that call must go on. | done | line 503 |
| Decline on a notification, for 'callId': the call ringing here, or (this page may not have heard of it) straight to the server. | missing | line 517 |
| Hangs up (a 1:1 call ends; before it's answered, the caller cancels it) or leaves a group call. | done | line 527 |

### `hooks/useVoice.js`

**partial** · 9 lines · This device's voice connection (voice/voiceClient.js): { status, guildId, channelId, selfMute, selfDeaf, micTesting, canSpeak, speaking, error, micError, audioBlocked }.

Needs: `voice/voiceClient.js`

Native: `app/src/calling` (`Calling::now`). Voice channels come with E3.

Verify: no test of its own; through `src/components/Sidebar.test.jsx`, `src/components/call/CallPanel.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

### `voice/soundboard.js`

**partial** · 250 lines · Guild soundboards (server/soundboard.js; docs/voice-and-calls.md, Soundboard).

Needs: `i18n/index.js`, `utils/api.js`, `voice/audioSettings.js`, `sounds/sounds.js`, `utils/ws-client.js`, `voice/voiceClient.js`

Native: `app/src/soundboard.rs`, `client/src/soundboard.rs`. `node native/compare/soundboard.mjs`. Choosing one's join sound comes with one's profile, adding, changing and deleting sounds with Guild Settings (E3).

Verify: `npx vitest run src/voice/soundboard.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| soundboard > plays sounds at their kind's volume × the sound's × the output | done | unit |
| soundboard > plays nothing deafened, in a call, or for a kind that is off | done | unit |
| soundboard > plays a sound from the event only on the device in that channel, cut at 5.2 s | done | unit |
| soundboard > stops a person's sound when they play another, not anyone else's | done | unit |
| soundboard > stops a person's sound even when their next one isn't heard here | done | unit |
| join sound > loads your join sound and follows changes from your other devices | missing | unit |
| how many are showing it (reloaded when sounds or guilds change) | done | line 34 |
| guildId -> how many are showing it (reloaded after a reconnect) | done | line 38 |
| Whether a sound played in 'channelId' (a join sound when 'join') should be heard here, and how loud: 0 for not at all. | done | line 53 |
| Plays a sound 'userId' played, stopping theirs before it (still loading or playing). | done | line 76 |
| a newer one came while this loaded | done | line 83 |
| Starts following the events (Layout, once logged in); 'null' stops and forgets everything. | done | line 123 |
| The guild's { sounds }, undefined until loaded (kept loaded while mounted). | done | line 151 |
| Only here, at the soundboard volume (the picker's and settings' preview). | done | line 189 |
| Your join sound and what it can be: { joinSoundId, guilds: [{ id, name, sounds }] } (every guild you're in that has sounds), undefined until loaded (kept loaded while mounted). | missing | line 205 |
| Every guild you're in that has sounds, [{ id, name, sounds }] in your rail's order (the soundboard panel plays any of them anywhere), undefined until loaded. | done | line 217 |

### `voice/soundClip.js`

**missing** · 112 lines · Getting a file ready to be a soundboard sound (Guild Settings → Soundboard).

Needs: `voice/soundboard.js`

Verify: `npx vitest run src/voice/soundClip.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| soundClip > uploads small, short MP3s and WAVs as they are | missing | unit |
| soundClip > cuts from just before the sound starts, keeping 5.2 s when there are | missing | unit |
| soundClip > mixes to mono from the start chosen, at most 5.2 s, fading the edges | missing | unit |
| soundClip > writes a 16-bit mono WAV | missing | unit |
| soundClip > names a sound after its file | missing | unit |
| -40 dBFS: quieter than this before the sound starts is skipped | missing | line 14 |
| The file's sound, decoded at 48 kHz (whatever it was). | missing | line 17 |
| Where a cut should start: just before 'buffer''s first sample louder than silence, but early enough to keep MAX\_SECONDS when the file has them. | missing | line 80 |
| A picked file as the Blob to upload: as it is when it fits, otherwise MAX\_SECONDS of it from where its sound starts. | missing | line 99 |

### `hooks/useCall.js`

**done** · 14 lines · This device's call (voice/callClient.js): null or { id, groupId, peerId, peerName, callerName, outgoing, state: 'ringing' \| 'connecting' \| 'active', answeredAt, participants }.

Needs: `voice/callClient.js`

Native: `client/src/calls` (`Calls::now`).

Verify: no test of its own; through `src/components/Dm.test.jsx`, `src/components/DmMenu.test.jsx`; on screen through `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`

### `hooks/useVoiceMemberDrag.js`

**done** · 63 lines · Dragging someone in a voice channel onto another voice channel in the channel list (GuildSidebar), like Discord's Move Members: for the guild's owner and Administrators, on a computer (a phone's long press on someone is their volume).

Needs: `hooks/usePointerDrag.js`

Native: `app/src/channels/carrying.rs`. `node native/compare/voice-move.mjs`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

### `components/guild/VoiceChannelSettings.jsx`

**done** · 87 lines · A voice channel's own settings in its Overview (ChannelDialog), like Discord's: the bitrate its microphones go out at, how many people can be in it, and its voice region (shown only when there's more than one; server/voiceRegions.js).

Needs: `i18n/index.js`, `services/voiceService.js`, `components/MessageReactions.jsx`

Native: `app/src/channel_dialogs/voice.rs`. `node native/compare/channel-dialogs.mjs <folder> all`.

Verify: `node e2e/regions.mjs`, `node e2e/voicemove.mjs`; no test of its own; through `src/components/guild/GuildSidebar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | radio | 33 | done | by hand |
| change | range | 43 | done | by hand |
| change | range | 59 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Flags as Twemoji: a &lt;select> could only show text, and Windows has no flag emoji. | done | line 24 |

### `hooks/useVolumeMenu.js`

**partial** · 63 lines · Opens the volume popover (voice/UserVolumeMenu.jsx) for someone you can hear: a click (or Enter) on them, a right click there or a long press; 'inRoom': you're connected to the voice channel or call they're shown in (everyone there but you can be adjusted).

Needs: `i18n/index.js`, `hooks/useVoice.js`, `hooks/useLongPress.js`

Native: `app/src/calling/people.rs`. In a call a press on somebody's picture opens it until there are profile cards (E5), which that opens today; the right button and Enter do what they do today.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/guild/VoiceChannelMembers.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

### `components/voice/UserVolumeMenu.jsx`

**partial** · 147 lines · How loud one person is on this device (Discord's User Volume), 0–200% (100% where voices can't be boosted, userVolumes.js 'maxUserVolume'): a slider floating by 'anchor' (a rect) on a computer, a sheet from the bottom on a phone ('sheet').

Needs: `i18n/index.js`, `voice/userVolumes.js`, `utils/copyId.js`, `utils/menuPlacement.js`, `hooks/useBackCloses.js`

Native: `app/src/calling/volume.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`. That it closes when the window changes or is left wasn't tried.

Verify: `node e2e/uservolume.mjs`, `node e2e/camerafocus.mjs`, `node e2e/camera.mjs`, `node e2e/profilecards.mjs`; no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/guild/VoiceChannelMembers.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | range `.user-volume-slider` | 69 | done | uservolume.mjs |
| click | button “Reset to 100%” | 82 | done | by hand |
| click | button “Copy User ID” | 90 | done | by hand |
| pointerdown, clickcapture, click, contextmenu | div `.action-sheet-backdrop` | 106 | n/a (phone) | uservolume.mjs |
| click | div “{{name}}: volume” | 118 | n/a (phone) | by hand |
| contextmenu | div “{{name}}: volume” | 133 | done | by hand |
| listens | `keydown` on window |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `blur` on window |  | partial | by hand |
| listens | `resize` on window |  | partial | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A click only counts from a touch that started on the sheet (not the finger lifting from the long press that opened it). | n/a (phone) | line 22 |

### `components/voice/VoiceIcons.jsx`

**done** · 31 lines · A phone's other camera (front or back).

Needs: `components/Icon.jsx`

Native: `app/build.rs`. A phone's other camera is only for phones.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/guild/VoiceChannelMembers.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Headphones, struck through when deafened (Font Awesome's free set has no such icon). | done | line 23 |

### `components/guild/VoiceChannelMembers.jsx`

**done** · 52 lines · Who's in a voice channel, under it in the channel list (like Discord): picture (ringed while they talk, when you're in the channel too and can hear it), name, Live while sharing their screen, a camera while theirs is on, mute/deafen icons, and an ear on a bot that can hear the channel (Listen).

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `components/voice/UserAvatar.jsx`, `hooks/useVolumeMenu.js`, `hooks/useProfileCard.js`, `components/ProfilePopover.jsx`, `components/voice/UserVolumeMenu.jsx`, `components/voice/VoiceIcons.jsx`

Native: `app/src/channels/talking.rs`. `node native/compare/voice-channel.mjs`, `compare/channels.mjs`. Dragging them: `compare/voice-move.mjs`.

Verify: `npx vitest run src/components/guild/VoiceChannelMembers.test.jsx`; `node e2e/profilecards.mjs`, `node e2e/voicemove.mjs`, `node e2e/camera.mjs`, `node e2e/screenshare.mjs` (and 3 more scripts that touch it)

| Behaviour or edge case | Status | From |
|---|---|---|
| VoiceChannelMembers > puts an ear on bots that can hear the channel, and only on them | done | unit |
| VoiceChannelMembers > opens someone's profile card from their picture | done | unit |
| Bots join voice by themselves, so they can't be moved. | done | line 33 |

### `components/voice/VoiceControls.jsx`

**done** · 40 lines · Mute and deafen buttons (in the user panel, and the voice channel view).

Needs: `i18n/index.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `components/voice/VoiceIcons.jsx`

Native: `app/src/calling/controls.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`.

Verify: `node e2e/voicesettings.mjs`; no test of its own; through `src/components/UserPanel.test.jsx`, `src/components/call/CallPanel.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Unmute / Mute” | 15 | done | by hand |
| click | button “Undeafen / Deafen” | 26 | done | voicesettings.mjs |

### `components/voice/StreamQualityPicker.jsx`

**partial** · 67 lines · Screen share quality, as Discord's: resolution and frame rate (voice/streamSettings.js), remembered on this device.

Needs: `i18n/index.js`, `voice/streamSettings.js`

Native: `quality` in `app/src/calling/screen_picker.rs`. `node native/compare/screen.mjs`. In Settings with E5.

Verify: `node e2e/streamquality.mjs`, `node e2e/gamecapture.mjs`; no test of its own; through `src/components/voice/ScreenPicker.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.stream-quality-option` | 13 | done | streamquality.mjs |

### `components/voice/ScreenPicker.jsx`

**partial** · 168 lines · Games (Windows: game capture, electron/gameCapture.js) as picker entries: shared through their window's source, then captured from inside the game (voiceClient startScreenShare).

Needs: `i18n/index.js`, `utils/desktop.js`, `voice/voiceClient.js`, `components/guild/Modal.jsx`, `hooks/useVoice.js`, `components/voice/StreamQualityPicker.jsx`

Native: `app/src/calling/screen_picker.rs`, `looks` in `voicaw-screen`, `Others` in `voicaw-sound`. `node native/compare/screen.mjs`, `cargo test -p voicaw-screen -p voicaw-sound`. Games: `node native/compare/games.mjs`.

Verify: `npx vitest run src/components/voice/ScreenPicker.test.jsx`; `node e2e/gamecapture.mjs`, `node e2e/streamsound.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 101 | done | by hand |
| click | button “Cancel” | 105 | done | by hand |
| click | button “Go Live” | 106 | done | unit |
| click | button `.settings-tab` | 114 | done | by hand |
| click, doubleclick | button `.screen-picker-source` | 135 | done | gamecapture.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| ScreenPicker > lists screens, then windows, and goes live with the one picked and its sound | done | unit |
| ScreenPicker > shares sound from the app's own microphone where that's how the system gives it (Linux) | done | unit |
| ScreenPicker > opens on the games running, shared through their window and then captured from inside | partial (not tried with a real game) | unit |
| ScreenPicker > has no Games tab while no game runs | done | unit |
| ScreenPicker > offers no sound where the system can't share it, and picks again if the source went | done | unit |
| ScreenPicker > picks the stream's quality, greying out what the server doesn't allow | done | unit |
| A game running: start on it. With only windows to show (no screens listed), there. | done | line 42 |

### `components/voice/GoLiveDialog.jsx`

**done** · 36 lines · A browser's step before its own screen picker: the stream's quality, then Go Live (a click, which the browser needs to ask what to share).

Needs: `i18n/index.js`, `voice/voiceClient.js`, `components/guild/Modal.jsx`, `hooks/useVoice.js`, `components/voice/StreamQualityPicker.jsx`

Native: `app/src/calling/screen_picker.rs`, where the desktop asks what to share (Wayland). `node native/compare/screen.mjs`.

Verify: `node e2e/callscreenshare.mjs`, `node e2e/camerafocus.mjs`, `node e2e/screenshare.mjs`, `node e2e/streamcorner.mjs` (and 7 more scripts that touch it); no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/voice/VoiceBar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 24 | done | by hand |
| click | button “Go Live” | 25 | done | callscreenshare.mjs |

### `components/voice/ScreenShareButton.jsx`

**partial** · 43 lines · Share your screen / stop sharing, while you're in a voice channel with Video, or in a DM or group call (always allowed there, end-to-end encrypted like the rest of the call).

Needs: `i18n/index.js`, `utils/desktop.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `components/voice/ScreenPicker.jsx`, `components/voice/GoLiveDialog.jsx`

Native: `screen` in `app/src/calling/controls.rs`. `node native/compare/screen.mjs`. Voice channels come with E3.

Verify: `node e2e/camerafocus.mjs`; no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/voice/VoiceBar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.className` | 27 | done | by hand |

### `components/voice/CameraButton.jsx`

**partial** · 41 lines · Turn your camera on or off, once you're in a voice channel with Video, or in a call; on a phone or tablet, while it's on, a second button switches between the front and back camera.

Needs: `i18n/index.js`, `utils/presence.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `components/voice/VoiceIcons.jsx`

Native: `app/src/calling/controls.rs` (`camera`), `mod.rs` (`Calling::toggle_camera`). `node native/compare/camera.mjs`. Voice channels come with E3.

Verify: `npx vitest run src/components/voice/CameraButton.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.className` | 17 | done | by hand |
| click | button “Switch camera” | 28 | n/a (phone) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| CameraButton > turns the camera on and off | done | unit |
| CameraButton > switches a phone's camera only while it's on | n/a (phone) | unit |
| CameraButton > has no switch on a computer | done | unit |

### `components/voice/SoundboardPanel.jsx`

**done** · 177 lines · The soundboard (like Discord's), opened from the voice controls while you're in one of a guild's voice channels: its sounds as buttons, then every other guild you're in's sounds under that guild's name (any of them plays here), a click playing one for everyone in the channel (Speak and Use Soundboard, not deafened), the speaker beside each playing it to you alone (your join sound is chosen in your profile).

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `utils/permissions.js`, `utils/menuPlacement.js`, `hooks/useBackCloses.js`, `hooks/useVoice.js`, `components/MessageReactions.jsx`, `voice/soundboard.js`

Native: `app/src/soundboard/panel.rs`. `node native/compare/soundboard.mjs`.

Verify: `node e2e/soundboard.mjs`; no test of its own; through `src/components/voice/VoiceBar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Play {{name}} for everyone here” | 86 | done | by hand |
| click | button “Preview {{name}} (only you hear it)” | 96 | done | by hand |
| click, contextmenu | div `.action-sheet-backdrop` | 148 | n/a (phone) | soundboard.mjs |
| click | div “Soundboard” | 149 | n/a (phone) | soundboard.mjs |
| listens | `keydown` on window |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `resize` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Played too often: that one just doesn't play. | partial (not tried) | line 73 |

### `components/voice/SoundboardButton.jsx`

**done** · 41 lines · Opens the soundboard (SoundboardPanel), while you're connected to a guild's voice channel.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `components/voice/SoundboardPanel.jsx`

Native: `app/src/soundboard/panel.rs`. `node native/compare/soundboard.mjs`.

Verify: `node e2e/soundboard.mjs`; no test of its own; through `src/components/voice/VoiceBar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Soundboard” | 19 | done | soundboard.mjs |

### `components/voice/PushToTalkButton.jsx`

**partial** · 57 lines · Hold to talk, with push to talk on (voice/pushToTalk.js): in the voice bar and the call views, for phones (no key to hold) and anyone without a key chosen.

Needs: `i18n/index.js`, `voice/pushToTalk.js`, `hooks/useVoice.js`, `components/voice/VoiceIcons.jsx`

Native: `app/src/calling/controls.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`. That it lets go when it goes away mid-press wasn't tried.

Verify: `npx vitest run src/components/voice/PushToTalkButton.test.jsx`; `node e2e/pushtotalk.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, pointerup, pointercancel, lostpointercapture, keydown, keyup, blur, contextmenu | button “You're muted” | 35 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| PushToTalkButton > only shows in voice with push to talk on | done | unit |
| PushToTalkButton > talks while held, by pointer or keyboard | done | unit |
| PushToTalkButton > lets go when it goes away mid-press, but leaves the key alone | partial | unit |
| PushToTalkButton > is greyed out while muted | done | unit |
| A long press on a phone would open the system's menu or select text. | n/a (phone) | line 49 |

### `utils/voiceTitle.js`

**done** · 20 lines · What you're in voice with, as the voice bar shows it and the Android app's ongoing-call notification: "Call with Sam", "Call in Weekend", "General / Our guild".

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/groupDisplay.js`

Native: `app/src/calling/bar.rs`. `node native/compare/voice-channel.mjs`, `compare/calls.mjs`.

Verify: no test of its own; through `src/components/voice/VoiceBar.test.jsx`; on screen through `node e2e/calls.mjs`, `node e2e/gamecapture.mjs`

### `components/voice/VoiceBar.jsx`

**partial** · 137 lines · Above the user panel while you're in voice (like Discord): the connection state, which channel or call (a link to it), the voice channel's chat (opens or closes it; marked while it has unread messages), camera, share screen, the soundboard (voice channels) and the disconnect button, and with push to talk on a button to hold.

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/profiles.js`, `voice/voiceClient.js`, `voice/callClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `hooks/useCall.js`, `components/voice/ScreenShareButton.jsx`, `components/voice/CameraButton.jsx`, `components/voice/SoundboardButton.jsx` and 2 more

Native: `app/src/calling/bar.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`, `compare/camera.mjs`, `compare/voice-channel.mjs`. Its chat button: `compare/voice-chat.mjs`. The soundboard's: `compare/soundboard.mjs`.

Verify: `npx vitest run src/components/voice/VoiceBar.test.jsx`; `node e2e/calls.mjs`, `node e2e/gamecapture.mjs`, `node e2e/rejoin.mjs`, `node e2e/voice.mjs` (and 33 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Dismiss” | 45 | done | calls.mjs |
| click | button “Hang up / Disconnect” | 81 | done | calls.mjs |
| click | button “Click to turn on sound” | 109 | n/a (browser) | by hand |
| click | button “Dismiss” | 118 | missing | calls.mjs |
| click | button “Dismiss” | 126 | done | calls.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| VoiceBar > opens and closes the voice channel's chat | done | unit |
| VoiceBar > marks the chat while it has unread messages, unless it's open or muted | done | unit |
| VoiceBar > has no chat button in a call (the title opens the conversation) | done | unit |
| As the channel list: a muted channel's chat is only marked for mentions. | done | line 57 |

### `voice/streamWindow.js`

**done** · 22 lines · The watched screen share in a window of its own (popoutWindow.js): a blank window that StreamPopout draws the stream into (same origin, so the &lt;video> plays the same LiveKit track).

Needs: `i18n/index.js`, `voice/popoutWindow.js`

Native: `app/src/own_window.rs`, `calling/elsewhere.rs`. `node native/compare/elsewhere.mjs`.

Verify: `npx vitest run src/voice/streamWindow.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| the popped-out stream window > opens a named window with the page's styles and theme, to draw into | done | unit |
| the popped-out stream window > follows theme changes and styles added later | partial (drawn as everything else is; not tried) | unit |
| the popped-out stream window > says so when the browser blocks it | n/a (browser) | unit |
| the popped-out stream window > brings the open one forward rather than opening another | n/a (there is no button for it while it is open) | unit |
| the popped-out stream window > notices it being closed, by us or by the person | done | unit |
| the popped-out stream window > closes when this page goes, and starts afresh in a window left from before | done | unit |
| The element the popped-out stream is drawn into, or null when it isn't popped out. | done | line 19 |

### `hooks/useStreamWindow.js`

**done** · 8 lines · Where the popped-out screen share is drawn (voice/streamWindow.js), or null when it isn't.

Needs: `voice/streamWindow.js`

Native: `Calling::is_in_window`. `node native/compare/elsewhere.mjs`.

Verify: no test of its own; through `src/components/voice/StreamCorner.test.jsx`; on screen through `node e2e/camerafocus.mjs`, `node e2e/streampopout.mjs`

### `hooks/useStreamOnPage.js`

**done** · 30 lines · Whether a page (a voice channel's, a call panel) is showing the watched stream.

Native: `Calling::is_on_page`. `node native/compare/elsewhere.mjs`.

Verify: no test of its own; through `src/components/Layout.test.jsx`, `src/components/voice/StreamCorner.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Called by a StreamView drawn on a page (not the corner's, nor a popped-out one). | done | line 22 |

### `hooks/useStreamZoom.js`

**done** · 178 lines · Zooming into a watched stream (StreamView): the wheel zooms on the point under the pointer, two fingers pinch, one pointer drags a zoomed stream around, and the bar's buttons and slider call zoomBy / setScale (on the middle).

Needs: `utils/imageZoom.js`

Native: `Screen` in `client/src/zoom.rs`, `app/src/calling/stage.rs`. `cargo test -p voicaw-client zoom`, `node native/compare/watching.mjs`.

Verify: `npx vitest run src/hooks/useStreamZoom.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `wheel` on el |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| stream zoom geometry > keeps the point under the wheel where it is, even while the picture is shorter than the stage | done | unit |
| stream zoom geometry > keeps a short side inside the stage and a long one covering it | done | unit |
| stream zoom geometry > is centred at 100% and stops at 800% | done | unit |
| Several moves can come before the next render (two fingers, a fast drag): each builds on the last. | done | line 74 |
| React's wheel listener is passive, so it can't stop the page from scrolling. | n/a (browser) | line 118 |

### `voice/fullScreen.js`

**done** · 18 lines · Full screen for a voice view's element (a watched stream, a focused camera), in the document it's in (a pop-out window's, when it's there): leaves full screen if anything is in it, else puts 'element' in it.

Native: `app/src/full.rs`, with videos. `node native/compare/watching.mjs`, `node native/compare/film.mjs`.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/voice/StreamView.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

### `components/voice/StreamView.jsx`

**partial** · 401 lines · The screen share being watched, big (the voice channel view's stage, or its own window when popped out) or small in a corner ('corner', StreamCorner, while no page shows it; 'onOpen' goes to its channel or call, 'openLabel' saying which): the video, whose it is, who else is watching it (like Discord's viewers; never you), its volume, its quality (which copy this device downloads; not in the corner, no room), zoom…

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `voice/userVolumes.js`, `voice/streamViewSettings.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `components/voice/UserAvatar.jsx`, `components/voice/VoiceIcons.jsx`, `voice/streamWindow.js`, `hooks/useStreamOnPage.js` and 3 more

Native: `app/src/calling/stage.rs`, `stage_bar.rs`, `show.rs`. `node native/compare/watching.mjs`, `compare/elsewhere.mjs`, `compare/camera.mjs`, `compare/screen.mjs`.

Verify: `npx vitest run src/components/voice/StreamView.test.jsx`; `node e2e/camerafocus.mjs`, `node e2e/streamzoom.mjs`, `node e2e/streamcorner.mjs`, `node e2e/streamvolume.mjs` (and 9 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| doubleclick | div `.stream-view` | 87 | done | unit |
| click | button `.stream-button` | 121 | done | streampopout.mjs |
| click | button “Bring back” | 126 | done | camerafocus.mjs |
| click | button “Pop out” | 130 | done | unit |
| click | button “Full screen” | 135 | done | unit |
| click | button `.stream-button` | 139 | done | streampopout.mjs |
| click, blur, doubleclick | button `.stream-watchers-button` | 186 | done | streamwatchers.mjs |
| click, doubleclick | button “Fit the stream (back to 100%)” | 228 | done | unit |
| click, doubleclick | button “Zoom out” | 242 | done | unit |
| change, doubleclick | range “Zoom” | 253 | done | unit |
| click, doubleclick | button “Zoom in” | 266 | done | unit |
| click, blur, keydown, doubleclick | button `.stream-button` | 291 | done | streampopout.mjs |
| doubleclick | div `.stream-view-quality-list` | 308 | done | streamviewquality.mjs |
| mousedown, click | button `.stream-view-quality-item` | 311 | done | camerafocus.mjs |
| click | button “You're deafened” | 373 | done | by hand |
| change, doubleclick | range “{{percent}}%” | 384 | done | by hand |
| key | `Escape` |  | done | by hand |
| listens | `resize` on video |  | done | unit |
| listens | `loadedmetadata` on video |  | n/a (browser) | by hand |
| listens | `pointermove` on stage |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| StreamView volume > sets the stream’s own volume, up to 200% | done | unit |
| StreamView volume > stops at 100% where voices can’t be boosted | n/a (browser) | unit |
| StreamView volume > mutes, and unmuting goes back to the volume it had | done | unit |
| StreamView volume > is disabled while deafened | done | unit |
| StreamView volume > isn’t offered for our own stream | done | unit |
| StreamView with a camera > shows the camera, not a screen: no Live, nobody watching, no zoom buttons | done | unit |
| StreamView with a camera > sets the person’s volume, not a stream’s, and mutes back to what it was | done | unit |
| StreamView with a camera > ✕ goes back to everyone and leaves a watched stream alone | done | unit |
| StreamView with a camera > is called Close where going back to everyone means nothing | done | unit |
| StreamView with a camera > rings them while they talk, and says when their mic is off | done | unit |
| StreamView with a camera > says so while the camera is paused | partial (not checked with a real one) | unit |
| StreamView with a camera > has no volume or quality for your own, mirrored, also while zoomed | partial (not looked at zoomed) | unit |
| StreamView watchers > shows how many others watch, and lists them on a click | done | unit |
| StreamView watchers > shows nothing when nobody else watches | done | unit |
| StreamView quality > picks which copy of others’ streams this device downloads, and shows the size arriving | done | unit |
| StreamView quality > isn’t offered for our own stream or in the corner | done | unit |
| StreamView zoom > zooms in and out with the buttons, and the percentage fits it again | done | unit |
| StreamView zoom > moves in powers of two along the slider, up to 800% | done | unit |
| StreamView zoom > zooms on the point under the wheel, and drags around inside the picture | done | unit |
| StreamView zoom > isn’t in the corner | done | unit |
| The bar fades after a few seconds without the pointer moving over the stage (with a mouse: fingers have no pointer to move), unless the pointer is on it or something in it has the… | done | line 147 |
| How many others watch ('watchers': [{ id, username }], voiceClient), with their pictures (not in the corner or on a phone: no room); a click lists their names. | done | line 173 |
| Zoom out, a slider and zoom in, then (while zoomed) the percentage, which fits it again. | done | line 219 |

### `voice/stage.js`

**partial** · 17 lines · What a voice page shows big, on this device: the focused camera, else the watched stream.

Native: `app/src/calling/looking.rs`, `elsewhere.rs`. `node native/compare/watching.mjs`, `compare/elsewhere.mjs`. One's own comes with the next piece of E2.

Verify: `npx vitest run src/voice/stage.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| stageOf > shows the focused camera over a watched stream, else the stream | done | unit |
| cornerOf > never shows your own, falling back to a stream you watch | missing | unit |
| What goes small in the corner once no page shows the stage: never your own (you know what you look like, and your screen is your screen), so a watched stream if your own camera is… | missing | line 10 |

### `components/voice/StreamCorner.jsx`

**partial** · 49 lines · Someone else's screen share you're watching or camera you've focused, small in a corner while no page shows it (you went to another channel or conversation), as Watch Together's player does: it keeps playing, with its volume, a way back to its channel or call, pop out and stop watching.

Needs: `i18n/index.js`, `utils/profiles.js`, `services/cornerSlot.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `hooks/useCall.js`, `hooks/useStreamWindow.js`, `hooks/useStreamOnPage.js`, `components/voice/StreamView.jsx`, `voice/stage.js`

Native: `app/src/calling/elsewhere.rs`. `node native/compare/elsewhere.mjs`, `compare/camera.mjs`. Voice channels' come with guilds (E3), and `compare/screen.mjs` has that one's own never comes.

Verify: `npx vitest run src/components/voice/StreamCorner.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| StreamCorner > shows a stream no page shows, small, and goes back to its voice channel | missing | unit |
| StreamCorner > goes back to the call it's from | done | unit |
| StreamCorner > carries a focused camera on, over a stream you watch; never your own | done | unit |
| StreamCorner > waits, sound only, while another player has the corner, and comes once it's free | done | unit |
| StreamCorner > keeps the corner from a video that comes after it | done | unit |
| StreamCorner > steps aside while a page shows the stream | done | unit |
| StreamCorner > isn't for your own stream, one popped out, or nothing watched | done | unit |
| One player in the corner at a time: while another has it, the stream keeps its sound only. | done | line 29 |

### `components/voice/StreamPopout.jsx`

**partial** · 37 lines · What's on the stage (the watched screen share or the focused camera) in its own window (voice/streamWindow.js), drawn from Layout so it carries on whichever page you're on.

Needs: `i18n/index.js`, `utils/profiles.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `voice/streamWindow.js`, `hooks/useStreamWindow.js`, `components/voice/StreamView.jsx`, `voice/stage.js`

Native: `app/src/calling/elsewhere.rs`. `node native/compare/elsewhere.mjs`, `compare/camera.mjs`, `compare/screen.mjs`.

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `voice/youtubeEmbed.js`

**done** · 149 lines · A YouTube player from youtube-nocookie.com, driven over the messages its embed page understands (what YouTube's iframe API script does, without loading that script: it would run YouTube's code in our page, next to the keys).

Native: `client/src/watch_party.rs` (`youtube`), `web`. The page is YouTube's own and not in a frame, so its player's functions are called and it's asked twice a second, instead of messages to and fro. `node native/compare/watch-party.mjs` (`--youtube`: with YouTube's own).

Verify: `npx vitest run src/voice/youtubeEmbed.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `message` on this.host |  | done | unit |
| listens | `load` on iframe |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| embedUrl > asks for the scripting interface without YouTube's own controls | done | unit |
| YouTubeEmbed > says it is listening until the frame answers, then follows what it reports | done | unit |
| YouTubeEmbed > ignores messages from anywhere else | done | unit |
| YouTubeEmbed > sends commands, and guesses the time between reports while playing | done | unit |
| Until the frame answers, say so every 250 ms (it may not be listening itself yet). | done | line 54 |
| Where the video is now (the last report moved on by the time since, while playing). | done | line 103 |
| Only YouTube's videos: a media server's play in a &lt;video> (mediaElementPlayer.js). | done | line 110 |
| Seeking a cued video starts it: useWatchPartySync cues it again at the new point instead. | done | line 115 |

### `voice/watchParty.js`

**partial** · 301 lines · Watch Together (server/watchParty.js): each voice channel's party as the server last said, and the server's clock, which every player follows.

Needs: `i18n/index.js`, `utils/api.js`, `utils/ws-client.js`, `utils/youtube.js`

Native: `client/src/watch_party.rs`, `app/src/watch_party.rs`. `node native/compare/watch-party.mjs`. `compare/watch-queue.mjs`. `compare/watch-media.mjs`. Playing the media server's videos comes with the next piece.

Verify: `npx vitest run src/voice/watchParty.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| mediaIdFromLink > reads the item out of links to the guild's media server's web app | done | unit |
| mediaIdFromLink > leaves other servers' links and anything else alone | done | unit |
| videoIdFromInput > takes links of every kind, and nothing else (that is searched for) | done | unit |
| looksLikeLink > tells links from words | done | unit |
| expectedPosition > moves on while playing, stops at the end, and stays put while paused | done | unit |
| formatClock > reads like a player | done | unit |
| movedItem > finds the one item a drag moved, and what it now sits before | done | unit |
| the store > loads a party and sets the clock from the answer | done | unit |
| the store > follows events, and their server time only ever moves the clock forward | done | unit |
| the store > applies what a change answers | done | unit |
| the store > reports a video's length once | done | unit |
| the activity log > comes whole from GET, then grows with the events (once each) | done | unit |
| the activity log > keeps the log when the last video is skipped, and forgets it when the channel emptied | done | unit |
| the activity log > keeps the last 100 | done | unit |
| channelId -> { guildId, users }: reloaded after a reconnect | done | line 30 |
| Ended without an action: the channel emptied, and the server forgot its log. | done | line 71 |
| Events missed while offline: ask again. | done | line 80 |
| The channel's party: undefined until known, null when there's none. | done | line 98 |
| Keeps the channel's party loaded while mounted (and reloaded after reconnecting). | done | line 126 |
| The one item 'next' moved compared with 'previous' (two orders of the same ids, after a drag), and the id it now sits before (null: the end); null if none moved. | done | line 237 |
| The place on the channel page the player sits over (WatchPartyPanel sets it). | done | line 273 |

### `hooks/useWatchPartySync.js`

**done** · 107 lines · Keeps 'embed' (a YouTubeEmbed, or a MediaElementPlayer for a media server's video) on the party's video, at the point the server's clock says, playing or paused as the party is: twice a second it compares and, if it has to, loads, plays, pauses or seeks.

Needs: `voice/youtubeEmbed.js`, `voice/watchParty.js`

Native: `client/src/watch_party.rs` (`Follower`), `app/src/watch_party/player.rs`. `node native/compare/watch-party.mjs`, `watch-film.mjs`.

Verify: `npx vitest run src/hooks/useWatchPartySync.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| useWatchPartySync > loads the party's video at the point the server says, and sets the volume | done | unit |
| useWatchPartySync > doesn't load again the video the frame was opened on | done | unit |
| useWatchPartySync > starts a video that should be playing, and gives up asking after three tries | done | unit |
| useWatchPartySync > moves a playing video back into step once it drifts | done | unit |
| useWatchPartySync > pauses with the party, at its point | done | unit |
| useWatchPartySync > loads the next video when the party moves on, and reports lengths it learns | done | unit |
| useWatchPartySync > leaves a video of the other kind to its own player | done | unit |
| useWatchPartySync > loads the video again on a click after it failed | done | unit |
| seconds off before a playing video is moved back into step | done | line 6 |
| play commands ignored in a row: the browser won't autoplay | done | line 9 |
| The frame opens on its first video by itself (its address): not loaded a second time. | done | line 25 |
| Seeking a cued YouTube video starts it: cue it again at the new point instead. | done | line 70 |
| A change from the server is acted on at once, not at the next check. | done | line 81 |
| It couldn't be loaded (a media server's video): try again. | done | line 96 |

### `voice/mediaElementPlayer.js`

**done** · 156 lines · A guild media server's video (Jellyfin or Emby, server/mediaServers.js) in a &lt;video>, for Watch Together (components/voice/WatchPartyPlayer.jsx).

Needs: `voice/youtubeEmbed.js`

Native: `app/src/watch_party/screening.rs`, `client/src/attachment/reel.rs` (HLS), `decoder/src/source.rs`. `node native/compare/watch-film.mjs`.

Verify: `npx vitest run src/voice/mediaElementPlayer.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| MediaElementPlayer > plays only media server videos | done | unit |
| MediaElementPlayer > loads a file from where the server says, at the party's point | done | unit |
| MediaElementPlayer > plays HLS through hls.js, starting where the party is | done | unit |
| MediaElementPlayer > asks again while the server doesn't know yet that you joined | done | unit |
| MediaElementPlayer > says why when the server won't give the address | done | unit |
| MediaElementPlayer > keeps only the latest of two loads | done | unit |
| which load() is current (a later one wins) | done | line 31 |
| Only videos from a media server: a YouTube one has its own player. | done | line 51 |
| Just joined, the server may not know yet that you're in the channel (LiveKit tells it a moment later), and the media server may be slow to answer: asked again a few times. | done | line 85 |
| A playing video moved on while its address was being asked for. | done | line 98 |
| Refused (autoplay) or interrupted by a new load: the sync tries again, and asks for a click after a few refusals. | done | line 130 |

### `voice/watchPartyWindow.js`

**done** · 27 lines · Watch Together's player in a window of its own (popoutWindow.js), drawn into by WatchPartyPlayer.

Needs: `i18n/index.js`, `voice/popoutWindow.js`

Native: `app/src/watch_party/away.rs`, in `app/src/own_window.rs`. `node native/compare/watch-away.mjs`.

Verify: no test of its own; through `src/components/voice/WatchPartyPanel.test.jsx`; on screen through `node e2e/watchparty.mjs`, `node e2e/watchsearch.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Where the popped-out player is drawn, or null when it isn't. | done | line 23 |

### `components/voice/WatchPartyPlayer.jsx`

**done** · 402 lines · Channels whose video was let load this session, with "Show YouTube videos straight away" off.

Needs: `contexts.js`, `i18n/index.js`, `utils/privacy.js`, `services/cornerSlot.js`, `components/Icon.jsx`, `utils/permissions.js`, `hooks/useVoice.js`, `voice/youtubeEmbed.js`, `voice/watchParty.js`, `hooks/useWatchPartySync.js`, `voice/mediaElementPlayer.js`, `voice/watchPartyWindow.js`

Native: `app/src/watch_party/player.rs`. `node native/compare/watch-party.mjs`. The media server's videos: `screening.rs`. The corner and its own window: `away.rs`. `node native/compare/watch-away.mjs`. It's the same player in all three places, so it goes on when it moves.

Verify: `node e2e/streamcorner.mjs`, `node e2e/watchparty.mjs`, `node e2e/mediaservers.mjs`, `node e2e/camerafocus.mjs` (and 5 more scripts that touch it); no test of its own; through `src/components/Layout.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Go to the voice channel” | 243 | done | streamcorner.mjs |
| click | button “Pop out” | 247 | done | streamcorner.mjs |
| click | button “Stop watching here” | 251 | done | by hand |
| doubleclick | div `.watch-party-shield` | 263 | done | streamcorner.mjs |
| click | button “Try again” | 268 | done | by hand |
| click | button “Click to watch” | 271 | done | by hand |
| click | button “Watch” | 279 | done | streamcorner.mjs |
| click | button “Pause / Play” | 294 | done | streamcorner.mjs |
| click | button “Skip” | 305 | done | streamcorner.mjs |
| change, pointerup, keyup, blur | range “Position in the video” | 320 | done | by hand |
| click | button “Unmute the video / Mute the video” | 336 | done | by hand |
| change | range “Video volume (just for you)” | 347 | done | by hand |
| click | button “Pop out” | 359 | done | streamcorner.mjs |
| click | button “Bring back” | 364 | done | streamcorner.mjs |
| click | button “Exit full screen / Full screen” | 369 | done | streamcorner.mjs |
| listens | `fullscreenchange` on doc |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Watch Together's player (voice/watchParty.js): the voice channel you're in, while its party has a video: YouTube's in its frame, the guild's media server's in a &lt;video>… | done | line 45 |
| The window goes once there's nothing to watch. | done | line 67 |
| YouTube waits for a click with "Show YouTube videos straight away" off; the guild's own media server doesn't. | done | line 118 |
| Small, it needs the corner, which shows one player at a time (services/cornerSlot.js): while another has it, this one plays on unseen (in step, with its sound) until it's free. | done | line 126 |
| the seek bar's value while dragged | done | line 136 |
| Over the slot while it's on screen (followed every frame: the phone layout slides panes). | done | line 139 |
| Full screen in the document it's in: the pop-out window's, when it's there. | done | line 194 |
| Clicks go to our controls, not the player's own (everyone's must stay in step). | done | line 262 |
| YouTube's frame, opened on the video playing when it appeared (later ones are loaded through it: a new address would reload it), at the party's point; 'data-item-id' tells the… | done | line 384 |

### `components/call/IncomingCall.jsx`

**done** · 48 lines · Someone calling you, over whatever page is open (like a phone's incoming call screen).

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/profiles.js`, `voice/callClient.js`, `components/Icon.jsx`, `utils/groupDisplay.js`, `hooks/useCall.js`, `components/voice/UserAvatar.jsx`

Native: `app/src/calling/ringing.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`, `compare/groupCalls.mjs`.

Verify: `node e2e/android.mjs`, `node e2e/calllog.mjs`, `node e2e/calls.mjs`, `node e2e/callscreenshare.mjs` (and 7 more scripts that touch it); no test of its own; through `src/components/Layout.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Decline” | 35 | done | calllog.mjs |
| click | button “Accept” | 38 | done | android.mjs |

### `utils/overlay.js`

**missing** · 39 lines · The desktop app's in-game overlay (electron/overlay.js, page in src/overlay/): what it shows of the voice channel or call you're in, sent by the main page (hooks/useGameOverlay.js).

Verify: `npx vitest run src/utils/overlay.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| overlayVoiceState > is null out of voice | missing | unit |
| overlayVoiceState > lists everyone in a call, you first, with who's talking and muted | missing | unit |
| overlayVoiceState > takes deafened from a guild channel's voice states, and its list while connecting | missing | unit |
| The overlay's voice state, or null when not in voice: { title, status, selfMute, selfDeaf, members: [{ id, name, avatar, speaking, muted, deafened, self }] }. | missing | line 4 |

### `hooks/useGameOverlay.js`

**missing** · 42 lines · The desktop app's in-game overlay (from Layout): tells the app who's in the voice channel or call you're in, and who's talking, whenever that changes (the app decides whether to show it: electron/overlay.js).

Needs: `utils/profiles.js`, `utils/desktop.js`, `utils/letterAvatar.js`, `hooks/useVoice.js`, `hooks/useCall.js`, `utils/voiceTitle.js`, `utils/overlay.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useNotificationCallActions.js`

**missing** · 27 lines · A ringing call's Answer or Decline on a browser's notification (service-worker.js), for the logged-in page (from Layout): sent to this page when it's open, or saved for it when the worker had to open the app (services/callNotificationActions.js).

Needs: `utils/android.js`, `voice/callClient.js`, `services/callNotificationActions.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `message` on navigator.serviceWor |  | missing | by hand |

### `components/voice/CameraVideo.jsx`

**done** · 37 lines · Someone's camera (yours mirrored, as in a mirror, unless it's a phone's back camera), filling its tile, their picture showing through until the first frame arrives.

Needs: `i18n/index.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `components/voice/UserAvatar.jsx`

Native: `camera` in `app/src/calling/streams.rs`, `show.rs`. `node native/compare/watching.mjs`, `compare/camera.mjs`.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

### `hooks/useCameraFocus.js`

**done** · 46 lines · What clicking someone's camera does (useVolumeMenu's 'action'): focuses it, or goes back to everyone from the one focused.

Needs: `i18n/index.js`, `voice/voiceClient.js`, `hooks/useVoice.js`

Native: `People::key` in `app/src/calling/people.rs`. `node native/compare/watching.mjs`, `compare/camera.mjs`, `compare/voice-page.mjs`.

Verify: no test of its own; through `src/components/call/CallPanel.test.jsx`; on screen through `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `Escape` |  | done | by hand |
| key | `ArrowLeft` |  | done | by hand |
| key | `ArrowRight` |  | done | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| While a camera is focused on a page: Escape goes back to everyone, the left and right arrows step through the cameras (on a slider, they're the slider's). | done | line 20 |

### `components/voice/StreamTile.jsx`

**partial** · 56 lines · A stream being watched while a camera is focused: still playing, with its sound, small among the people.

Needs: `i18n/index.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `voice/fullScreen.js`

Native: `small` in `app/src/calling/streams.rs`. `node native/compare/watching.mjs`. One's own comes with sharing.

Verify: `node e2e/camerafocus.mjs`, `node e2e/profilecards.mjs`, `node e2e/camera.mjs`, `node e2e/gamecapture.mjs` (and 18 more scripts that touch it); no test of its own; through `src/components/call/CallPanel.test.jsx`, `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, doubleclick, keydown | button “Stop watching” | 35 | done | screenshare.mjs |

### `components/call/CallStream.jsx`

**partial** · 57 lines · The stage of a DM or group call (the call panel, while you're in it): the watched screen share or the focused camera big (or a note while it's popped out into its own window); a stream watched while a camera is focused small under it; and a Watch Stream for every other one.

Needs: `i18n/index.js`, `voice/voiceClient.js`, `hooks/useVoice.js`, `voice/streamWindow.js`, `hooks/useStreamWindow.js`, `components/voice/StreamView.jsx`, `voice/stage.js`, `components/voice/StreamTile.jsx`

Native: `app/src/calling/streams.rs`, `panel.rs`. `node native/compare/watching.mjs`, `compare/elsewhere.mjs`, `compare/camera.mjs`, `compare/screen.mjs`.

Verify: `node e2e/camerafocus.mjs`, `node e2e/streampopout.mjs`, `node e2e/gamecapture.mjs`, `node e2e/screenshare.mjs` (and 7 more scripts that touch it); no test of its own; through `src/components/call/CallPanel.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Bring back” | 36 | done | camerafocus.mjs |
| click | button “Back to everyone / Stop watching” | 37 | done | camerafocus.mjs |
| click | button “Watch Stream” | 51 | done | camerafocus.mjs |

### `components/call/CallPanel.jsx`

**partial** · 124 lines · At the top of a DM while you're calling that person: both of you (ringed while talking, the mic icon when muted, their camera instead of their picture when it's on, Live while sharing their screen), the state or how long it's been going, a shared screen (CallStream) and the controls.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `voice/voiceClient.js`, `voice/callClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `hooks/useCall.js`, `components/voice/UserAvatar.jsx`, `hooks/useVolumeMenu.js`, `hooks/useProfileCard.js`, `components/ProfilePopover.jsx` and 10 more

Native: `app/src/calling/panel.rs`. `node native/compare/calls.mjs`, `compare/calling.mjs`, `compare/watching.mjs`, `compare/camera.mjs`, `compare/screen.mjs`.

Verify: `npx vitest run src/components/call/CallPanel.test.jsx`; `node e2e/callscreenshare.mjs`, `node e2e/camera.mjs`, `node e2e/camerafocus.mjs`, `node e2e/android.mjs` (and 6 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| doubleclick | div `.call-panel-person` | 80 | done | unit |
| click | button “Hang up” | 116 | done | callscreenshare.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| Focusing a camera in a call > focuses on a click, opens the volume on a right click or Enter never | done | unit |
| Focusing a camera in a call > ignores the second click of a double click | done | unit |
| Focusing a camera in a call > opens the volume on a long press | n/a (phone) | unit |
| Focusing a camera in a call > lets you focus your own, without a volume | done | unit |
| Focusing a camera in a call > shows the focused camera big once, with the person’s picture in their place; a click there goes back | done | unit |
| Focusing a camera in a call > keeps a watched stream playing small under a focused camera, one click from coming back | done | unit |
| Focusing a camera in a call > doesn’t push a focused camera aside when the other person starts sharing | partial (written, not checked) | unit |
| Focusing a camera in a call > Escape goes back to everyone, arrows step through the cameras; not over the volume menu | done | unit |
| Screen sharing in a 1:1 call > offers sharing your screen | done | unit |
| Screen sharing in a 1:1 call > opens the other person’s stream on its own, marked Live | done | unit |
| Screen sharing in a 1:1 call > doesn’t take over a stream already being watched (your own preview) | partial (written, not checked) | unit |
| Screen sharing in a 1:1 call > shows the watched stream | done | unit |
| Screen sharing in a group call > waits for Watch Stream | done | unit |

### `components/group/GroupCallPanel.jsx`

**partial** · 109 lines · A group's call, at the top of the group: who's in it, and Join; once you're in, ringed while talking, the mic icon when muted, their camera when it's on, Live while sharing their screen (Watch Stream to see it, CallStream), and the controls; clicking someone sets how loud they are for you; on a camera a click focuses it (shown big, CallStream) and a right click or a long press sets it.

Needs: `contexts.js`, `i18n/index.js`, `voice/callClient.js`, `components/Icon.jsx`, `hooks/useVoice.js`, `hooks/useCall.js`, `components/voice/UserAvatar.jsx`, `hooks/useVolumeMenu.js`, `hooks/useProfileCard.js`, `components/ProfilePopover.jsx`, `components/voice/UserVolumeMenu.jsx`, `components/voice/VoiceIcons.jsx` and 8 more

Native: `app/src/calling/panel.rs`, with a call with one person. `node native/compare/groupCalls.mjs`, `compare/watching.mjs`, `compare/camera.mjs`, `compare/screen.mjs`; a press on somebody's picture opens their volume until there are profile cards (E5).

Verify: `node e2e/camera.mjs`, `node e2e/callscreenshare.mjs`, `node e2e/camerafocus.mjs`, `node e2e/streamcorner.mjs` (and 32 more scripts that touch it); no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| doubleclick | div `.call-panel-person` | 60 | done | camera.mjs |
| click | button “Leave call” | 97 | done | camera.mjs |
| click | button “Join call” | 102 | done | groups.mjs |

### `voice/tileFit.js`

**done** · 15 lines · How wide camera tiles can be to fill a box without scrolling: tries every number of columns and keeps the biggest tile that fits.

Native: `client/src/tile_fit.rs`, with the same tests.

Verify: `npx vitest run src/voice/tileFit.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| fitTileWidth > lets one camera fill the box, up to the height it has | done | unit |
| fitTileWidth > puts two side by side on a wide box and on top of each other on a tall one | done | unit |
| fitTileWidth > never goes under the smallest size, scrolling instead, nor over the box | done | unit |
| fitTileWidth > copes with a box that has no size yet | done | unit |

### `hooks/useFittedTiles.js`

**done** · 25 lines · Keeps '--camera-tile-width' on the returned ref's element at the size that fills it with 'count' tiles (voice/tileFit.js), following its size.

Needs: `voice/tileFit.js`

Native: `fitted` in `app/src/calling/channel_page.rs`. `node native/compare/voice-page.mjs`.

Verify: no test of its own; through `src/components/guild/GuildView.test.jsx`; on screen through `node e2e/camerafocus.mjs`, `node e2e/profilecards.mjs`

### `components/voice/WatchPartyActivity.jsx`

**done** · 52 lines · One entry as a sentence: "alice skipped Me at the zoo".

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `voice/watchParty.js`

Native: `app/src/watch_party/side.rs`, `client/src/watch_party.rs` (`Log`). `node native/compare/watch-queue.mjs`.

Verify: `npx vitest run src/components/voice/WatchPartyActivity.test.jsx`; `node e2e/watchparty.mjs`, `node e2e/watchsearch.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Activity ({{count}})” | 34 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| WatchPartyActivity > shows nothing before anything happened | done | unit |
| WatchPartyActivity > folded, shows the latest; open, everything newest first, as sentences with times | done | unit |
| redraws the times when Settings → Date & time changes | done | line 26 |

### `components/voice/WatchPartySearchResults.jsx`

**done** · 68 lines · What a YouTube search in WatchPartyPanel found: 'search' is { query, results } (results null while searching).

Needs: `i18n/index.js`, `utils/privacy.js`, `components/Icon.jsx`, `voice/watchParty.js`

Native: `app/src/watch_party/search.rs`. `node native/compare/watch-queue.mjs`.

Verify: `node e2e/watchsearch.mjs`, `node e2e/mediaservers.mjs`, `node e2e/watchkeyboard.mjs`; no test of its own; through `src/components/voice/WatchPartyPanel.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Close the search results” | 20 | done | watchsearch.mjs |
| click | button `.isAdded` | 51 | done | by hand |

### `components/voice/WatchPartyMediaResults.jsx`

**done** · 83 lines · What a search of the guild's media server (Jellyfin or Emby) in WatchPartyPanel found: 'search' is { query, series, results } (results null while searching; 'series' { id, title } while a show's episodes are listed).

Needs: `i18n/index.js`, `components/Icon.jsx`, `voice/watchParty.js`

Native: `app/src/watch_party/search.rs`. `node native/compare/watch-media.mjs`.

Verify: `node e2e/watchsearch.mjs`, `node e2e/mediaservers.mjs`, `node e2e/watchkeyboard.mjs`; no test of its own; through `src/components/voice/WatchPartyPanel.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back to the results” | 21 | done | by hand |
| click | button “Close the search results” | 26 | done | watchsearch.mjs |
| click | button “Episodes” | 61 | done | by hand |
| click | button `.isAdded` | 65 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| In a show's list, its name goes without saying. | done | line 39 |

### `components/voice/WatchPartyPanel.jsx`

**done** · 294 lines · Watch Together on a voice channel's page, once you're in its voice: paste a YouTube link to add it, or search YouTube and add from what it finds (WatchPartySearchResults); with the guild's media server (Jellyfin or Emby, 'guild.media\_server') a switch beside the box searches it instead (WatchPartyMediaResults, shows opening to their episodes), and links to its own web app add that item; the player's place…

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `utils/permissions.js`, `voice/watchParty.js`, `voice/watchPartyWindow.js`, `hooks/useDragReorder.js`, `components/voice/WatchPartyActivity.jsx`, `components/voice/WatchPartySearchResults.jsx`, `components/voice/WatchPartyMediaResults.jsx`

Native: `app/src/watch_party/panel.rs`, `side.rs`, `queue.rs`. `node native/compare/watch-party.mjs`, `compare/watch-queue.mjs`. `compare/watch-media.mjs`. Its own window: `compare/watch-away.mjs`.

Verify: `npx vitest run src/components/voice/WatchPartyPanel.test.jsx`; `node e2e/watchparty.mjs`, `node e2e/watchsearch.mjs`, `node e2e/streamcorner.mjs`, `node e2e/mediaservers.mjs` (and 1 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Bring back” | 161 | done | streamcorner.mjs |
| mousedown | div `.watch-party-side` | 174 | done | watchparty.mjs |
| click | button “Close Watch Together” | 178 | done | by hand |
| click | button `.watch-party-source` | 186 | done | mediaservers.mjs |
| submit | form `.watch-party-add` | 199 | done | watchparty.mjs |
| change | text | 200 | done | by hand |
| pointerdown, click | button “Remove from the queue” | 270 | done | watchparty.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| WatchPartyPanel search > adds a link straight away, and searches for anything else | done | unit |
| WatchPartyPanel search > adds results one by one, marking them added | done | unit |
| WatchPartyPanel search > says when nothing was found or YouTube failed, and shows no thumbnails if YouTube waits | done | unit |
| WatchPartyPanel search > keeps the box focused when its buttons are pressed (a phone's layout moves otherwise) | done | unit |
| WatchPartyPanel with a media server > searches the media server first, YouTube when switched to | done | unit |
| WatchPartyPanel with a media server > opens a show to its episodes, and back | done | unit |
| WatchPartyPanel with a media server > adds links to the server's web app and YouTube's alike | done | unit |
| WatchPartyPanel with a media server > describes its videos in the queue | done | unit |
| Where words are searched for: the media server, once the guild has one (its admins set it up to be used), or YouTube. | done | line 45 |
| On a phone the keyboard goes, so the results have the screen. | n/a (phone) | line 100 |
| Pressing a button here leaves the box focused. | done | line 144 |

### `components/guild/VoiceChannelView.jsx`

**partial** · 306 lines · A voice channel's page: everyone in it as tiles (ringed while they talk, if you're in there too), and joining, or mute/deafen/share screen/disconnect once you're in.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `utils/permissions.js`, `hooks/useVoice.js`, `components/MessageReactions.jsx`, `voice/soundboard.js`, `components/voice/UserAvatar.jsx`, `hooks/useVolumeMenu.js`, `hooks/useProfileCard.js` and 19 more

Native: `app/src/calling/channel_page.rs`. `node native/compare/voice-page.mjs`. The soundboard's button and what it shows on tiles: `compare/soundboard.mjs`. Watch Together's button, place and banner: `compare/watch-party.mjs`.

Verify: `node e2e/camerafocus.mjs`, `node e2e/profilecards.mjs`, `node e2e/streamcorner.mjs`, `node e2e/streampopout.mjs` (and 28 more scripts that touch it); no test of its own; through `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Watch Together” | 108 | done | streamcorner.mjs |
| click | button “Disconnect” | 126 | done | camerafocus.mjs |
| click | button “Join Voice” | 141 | done | colours.mjs |
| doubleclick | li `.voice-tile` | 170 | done | camerafocus.mjs |
| click, doubleclick, keydown | button “Watch Stream” | 199 | done | camerafocus.mjs |
| click | button “Bring back” | 282 | done | camerafocus.mjs |
| click | button “Back to everyone / Stop watching” | 283 | done | camerafocus.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| Joining from here failed (full, or anything else): said here too, where a phone has no voice bar. | done | line 64 |
| Without Listen you're there but hear nobody (LiveKit sends you nothing). | done | line 70 |
| A stream being watched while a camera is on the stage: small, among the people. | done | line 83 |
| Once a video has played here, the panel stays open after the party ends (its activity log shows who skipped the last one) until closed. | missing | line 89 |

### `voice/micTest.js`

**missing** · 85 lines · Settings → Voice & video's microphone test, like Discord's "Let's Check": the microphone as a call would send it (the chosen device and processing, at the input volume, through noise suppression and the gate), drawn as a level and played back through the chosen speakers at the output volume.

Needs: `voice/audioSettings.js`, `voice/noise/noiseStages.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Starts the test; 'onLevel(level)' is called every frame with what's sent, and 'onGate(db, open)' every 50 ms with the level the gate sees and whether it's open. | missing | line 22 |

## Phase 10: Direct messages, notes, groups, bots' DMs, friends

The chats outside guilds, and the list they're in. Needs phases 1, 2, 3, 5, 6, 8, 9.

### `services/botDmService.js`

**partial** · 19 lines · Conversations with bots (server/botDms.js, routes/botDms.js).

Needs: `utils/api.js`

Native: `client/src/chat/conversation.rs`, `client/src/directory/requests.rs`; its test `a_bots_chat` has a real server. `node native/compare/bots.mjs`. Starting one (a person's menu) can be reached once guilds are there (E3).

Verify: no test of its own; through `src/components/BotDm.test.jsx`, `src/components/DmMenu.test.jsx`; on screen through `node e2e/botdms.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Returns the oldest message that was unread until now (null if none: where the "New" divider goes). | done | line 14 |

### `components/DmMenu.jsx`

**partial** · 102 lines · A conversation's menu in the DM list (right-click, or touch and hold on a phone): Mark As Read, Start Call (or Join Call, for a group whose call is on), Pin / Unpin (to the top of the list), Mute Conversation (for how long) / Unmute and (not for a group) global admins' items (Suspend Account...: utils/personMenu.js), Block / Unblock, Report and Copy User ID, like Discord's.

Needs: `hooks/useAuth.js`, `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/dateFormat.js`, `services/groupService.js`, `services/dmService.js`, `voice/callClient.js`, `utils/copyId.js`, `utils/channelMutes.js`, `components/ContextMenu.jsx`, `services/botDmService.js` and 3 more

Native: `app/src/conversation_menu.rs`. `node native/compare/menu.mjs`, `compare/calling.mjs`, `compare/groupCalls.mjs`. What admins can do comes with E5; bots' chats weren't tried yet.

Verify: `npx vitest run src/components/DmMenu.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Mark As Read” |  | done | unit |
| menu item | “Join Call / Start Call” |  | done | unit |
| menu item | “Unpin Conversation / Pin Conversation” |  | done | unit |
| menu item | “Unmute Conversation” |  | done | unit |
| menu item | “Mute Conversation” |  | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| the DM list menu > puts pinned conversations first, in the order pinned, and dims muted ones without a dot | done | unit |
| the DM list menu > right-clicking a person: Mark As Read, Start Call, Pin, Mute | partial | unit |
| the DM list menu > a global admin's menu has Suspend Account and Make Admin | missing | unit |
| the DM list menu > starts a call from the menu, opening the chat | done | unit |
| the DM list menu > a group's menu joins its call, marks it read and unmutes it; no call while in one | done | unit |

### `components/group/UserPicker.jsx`

**done** · 49 lines · A searchable list of people to tick (new group, adding members).

Native: `app/src/people_picker.rs`. `node native/compare/groups.mjs`.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/voice/UserAvatar.jsx`

Verify: no test of its own; through `src/components/group/GroupMembers.test.jsx`; on screen through `node e2e/groupcard.mjs`, `node e2e/grouppictures.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | search “Search people” | 21 | done | by hand |
| change | checkbox | 35 | done | by hand |

### `components/group/NewGroupDialog.jsx`

**partial** · 66 lines · Pick two or more people (and optionally a name) for a new group DM.

Native: `app/src/group/dialogs.rs`, `form_dialog.rs`. `node native/compare/groups.mjs`. Cancel wasn't pressed, only Escape.

Needs: `utils/mobilePanes.js`, `i18n/index.js`, `utils/errors.js`, `services/groupCrypto.js`, `services/groupKeys.js`, `components/guild/Modal.jsx`, `components/group/UserPicker.jsx`

Verify: no test of its own; through `src/components/DmSidebar.test.jsx`; on screen through `node e2e/notes.mjs`, `node e2e/friends.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 43 | partial | by hand |
| click | button “Creating… / Create Group” | 44 | done | by hand |
| change | input “Group name” | 53 | done | by hand |

### `components/DmSidebar.jsx`

**partial** · 233 lines · The conversation list: people, group DMs and conversations with bots ('botDms', tagged BOT; not end-to-end encrypted, see BotDm), most recent first.

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/presence.js`, `utils/profiles.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/group/GroupPicture.jsx`, `utils/groupDisplay.js`, `hooks/useLongPress.js`, `utils/friends.js`, `components/DmMenu.jsx` and 6 more

Verify: `npx vitest run src/components/DmSidebar.test.jsx`; `node e2e/notes.mjs`, `node e2e/friends.mjs`, `node e2e/menus.mjs`, `node e2e/adminmenu.mjs` (and 34 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “New group” | 106 | done | account.mjs |
| touchstart | div `.dm-user-list-container` | 124 | missing | notes.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| DmSidebar > renders one link per user with their username | done | unit |
| DmSidebar > lists friends and people you have a conversation with, not everyone | done | unit |
| DmSidebar > links to Friends, with how many requests are waiting | done | unit |
| DmSidebar > marks the conversation matching the current route as active | done | unit |
| DmSidebar > shows the status the API gave until the live one arrives | done | unit |
| DmSidebar > follows the live snapshot and status changes, with last seen for offline people | partial | unit |
| DmSidebar > falls back to the letter picture when the profile pic fails to load | done | unit |
| DmSidebar > marks conversations with unread messages, except the open one | partial | unit |
| The menu: right-click on a computer, touch and hold on a phone (on whichever row the touch started on). | missing | line 71 |

### `hooks/useAdminAlerts.js`

**missing** · 51 lines · Keeps utils/adminAlerts up to date for the logged-in user (Layout): loaded at login (a 403 means not an admin: nothing to show) and, for admins, again after a reconnect; changed by the 'admin\_alerts' event (which also reaches someone made an admin meanwhile).

Needs: `utils/api.js`, `utils/ws-client.js`, `utils/adminUsers.js`, `utils/adminAlerts.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`, `src/components/Settings.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useGroupList.js`

**partial** · 130 lines · Your group DMs, for the conversation list (Layout puts this in LayoutContext.groupList): [{ id, name, owner\_id, members: [{ id, username }], last\_timestamp, unread, last\_unread\_sender\_id, last\_unread\_timestamp }] (the last two: the newest unread message's), kept current by the websocket.

Needs: `utils/ws-client.js`, `services/groupService.js`, `services/groupCache.js`, `services/groupKeys.js`, `utils/callLog.js`

Verify: `npx vitest run src/hooks/useGroupList.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| useGroupList > clears a group read on another device, and recounts a partly read one | partial | unit |
| The list has come from the server at least once. | partial | line 21 |
| The name version each group's shown 'name' is from, so a slower decryption of an older one doesn't replace a newer one. | partial | line 27 |
| A summary from the server, without any plaintext 'name' (anyone could have written it; the decrypted one, already shown, stays until the new one is read). | partial | line 46 |
| One at a time: a group not seen on this device yet is opened (fetched and checked). | partial | line 63 |
| Read on one of your devices: nothing unread, or (read up to an older message) counted again. | partial | line 89 |
| A call you were in isn't news to you (the server counts it read too). | partial | line 101 |

### `hooks/useBotDmList.js`

**partial** · 84 lines · Your conversations with bots, for the conversation list (Layout puts this in LayoutContext.botDmList): [{ id, bot\_id, last\_timestamp, unread, last\_unread\_sender\_id, last\_unread\_timestamp }], kept current by the websocket.

Needs: `utils/profiles.js`, `utils/ws-client.js`, `services/botDmService.js`

Native: `client/src/directory/mod.rs`. `node native/compare/bots.mjs`.

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The list has come from the server at least once. | done | line 12 |
| The bots' names and pictures, which the app may not have from a guild. | done | line 24 |

### `hooks/useConversationSettings.js`

**partial** · 70 lines · Your pins and mutes for DMs and group DMs (the DM list's menu; server/conversationSettings.js), for the whole layout (Layout puts this in LayoutContext.conversationSettings).

Needs: `utils/ws-client.js`, `services/dmService.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/usePreferencesSync.js`

**missing** · 30 lines · Keeps utils/preferences up to date for the logged-in user (Layout): loaded at login and again after a reconnect (changes made elsewhere while offline), and changed by the 'preferences' event.

Needs: `utils/api.js`, `utils/ws-client.js`, `utils/preferences.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useBlocksSync.js`

**partial** · 29 lines · Keeps utils/blocks up to date for the logged-in user (Layout): loaded at login and after a reconnect, changed by the 'blocks' event; emptied on logging out.

Needs: `utils/api.js`, `utils/ws-client.js`, `utils/blocks.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useFriendsSync.js`

**partial** · 25 lines · Keeps utils/friends up to date for the logged-in user (Layout): loaded at login and after a reconnect, changed by the 'friends' event; emptied on logging out.

Needs: `utils/ws-client.js`, `utils/friends.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

### `hooks/useConversation.js`

**partial** · 557 lines · Older history is fetched in pages this size as you scroll up.

Needs: `i18n/index.js`, `utils/offlineMode.js`, `services/offlineCopy.js`, `utils/errors.js`, `services/floatingVideo.js`, `utils/catchUp.js`, `utils/ws-client.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/contactKeys.js`, `services/dmService.js`, `utils/attachmentMarkup.js` and 5 more

Verify: `npx vitest run src/hooks/useConversation.test.jsx src/hooks/loadingRace.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| useConversation and the offline copy > saves what it showed, and shows it read-only when the server is out of reach | partial | unit |
| useConversation and the offline copy > says so when nothing was saved | partial | unit |
| useConversation and the offline copy > doesn't use the copy when the server refuses | partial | unit |
| useConversation catching up > fetches what the websocket missed when told to (a notification opening the chat) | partial | unit |
| useConversation catching up > shows a message that came while the chat was loading | partial | unit |
| useConversation catching up > doesn't fetch from the server while showing the offline copy | missing | unit |
| keeps a message that came before the first page did | partial | unit |
| doesn't fetch twice when nothing came | partial | unit |
| A decrypted row with its link previews opened ('link\_embeds', drawn as a guild's are; see services/linkPreviewCrypto.js), when its sender's app made some. | missing | line 47 |
| One DM conversation (with 'chatUser'): checks their keys, loads and pages the history, sends, edits and deletes, and applies live changes from the websocket. | partial | line 57 |
| Bumped by retry() (an error state's Try again): loads it again. | partial | line 80 |
| Result of checking the contact's keys (see contactKeys): null while unknown, then 'trusted' \| 'verified' \| 'changed' \| 'invalid'. | missing | line 83 |
| Bumped to re-run the conversation load (e.g. after accepting a changed key). | missing | line 86 |
| Whose messages 'messages' are (the offline copy's key, 'chatKey'), and whether they came from the offline copy rather than the server. | partial | line 91 |
| Always the current render's messages, for handlers that run later. | missing | line 97 |
| The conversation currently being shown, so late responses for a previous one are ignored. | partial | line 101 |
| Load a conversation: check the contact's keys, derive the conversation key, then fetch the newest page. | partial | line 136 |
| Never use a key straight from the server: only one that's validly signed and matches what this device has seen for this person before. | missing | line 160 |
| The list can ask again (every scroll event near the top) before this page arrives. | partial | line 233 |
| Skip anything already shown (e.g. overlapping pages), which would otherwise render twice under the same key. | partial | line 252 |
| A message from the websocket (already decrypted): ours or theirs in this conversation. | partial | line 266 |
| The same message delivered again (by its header's id) shows a warning. | partial | line 293 |
| Sends 'text' (replying to 'replyTo', a message, if given). | missing | line 299 |
| Swap the real text in before sending: our own websocket echo of this message is matched to the pending one by plaintext. | missing | line 325 |
| The websocket echo may already have replaced it, or (a retry of one that did arrive) a reload brought it. | missing | line 333 |
| An edit clears the previews (the server too); this device makes them again. | missing | line 362 |
| Makes and stores the link previews for this device's message (stored as 'content'), if it can (services/linkPreviewService.js). | missing | line 367 |
| A message's earlier versions (EditHistoryDialog), decrypted: { versions: [{ plaintext (null if it can't be read), written\_at, edited }], edited\_at }. | missing | line 397 |
| Whatever the websocket missed (the phone asleep, a reconnect): the newest page again. | partial | line 410 |
| Searches the conversation on this device (services/searchIndex.js): 'params' from the search box (utils/searchQuery.js), 'options' searchConversation's. -> { total, messages }. | missing | line 430 |
| Only the text: no replies, reactions or previews. | missing | line 439 |
| Changes while the chat is still loading, before the listeners below can decrypt them (useCatchUp). | partial | line 451 |
| another conversation, or a message not loaded here | partial | line 491 |

### `components/Dm.jsx`

**partial** · 219 lines · A DM conversation: header (with the contact's status and the call button), the call with them if there is one (CallPanel), then the chat itself (ChatPane).

Needs: `contexts.js`, `i18n/index.js`, `utils/presence.js`, `utils/profiles.js`, `utils/privacy.js`, `services/encryptionService.js`, `services/dmService.js`, `voice/callClient.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `hooks/useCall.js`, `utils/blocks.js` and 11 more

Native: `app/src/direct.rs`, with `chat_pane.rs`. `node native/compare/direct.mjs`, `compare/safety.mjs`, `compare/calling.mjs`. What asks about notifications comes with E6.

Verify: `npx vitest run src/components/Dm.test.jsx`; `node e2e/dmheader.mjs`, `node e2e/moderation.mjs`, `node e2e/presence.mjs`, `node e2e/account.mjs` (and 54 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Unblock” | 121 | done | moderation.mjs |
| click | button “Call {{name}}” | 126 | done | by hand |
| click | button “Pinned messages” | 138 | done | unit |
| click | button “Compare safety numbers” | 165 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Dm > shows the empty state when there is no active conversation | missing | unit |
| Dm > blocks a conversation whose keys can't be verified, without loading it | done | unit |
| Dm > fetches and displays decrypted messages for a valid conversation | done | unit |
| Dm > optimistically shows a pending message then marks it sent once the server responds | missing | unit |
| Dm > keeps a message that could not be sent, also after leaving the chat, and retries it with the same nonce | missing | unit |
| Dm > stops showing a message as unsent once it turns up after all (the answer was lost) | partial | unit |
| Dm > deletes a message that could not be sent without asking the server | missing | unit |
| Dm > appends an incoming new\_dm websocket event for the active conversation | done | unit |
| Dm > saves an edit, encrypted | missing | unit |
| Dm > saving an edit left empty or only whitespace just cancels it | missing | unit |
| Dm > on a phone, edits in the message box and saves with Save | missing | unit |
| Dm > on a phone, the editing bar's × stops editing and empties the box, keeping it focused | missing | unit |
| Dm > marks messages read for the active conversation | done | unit |
| Dm focus > focuses the message box when a conversation opens, and when switching to another | done | unit |
| Dm focus > doesn't focus it on a phone (that would open the keyboard) | n/a (phone) | unit |
| Dm focus > doesn't take the focus from another text box | missing | unit |
| Dm drafts > keeps what was typed when leaving the page and coming back | missing | unit |
| Dm drafts > swaps drafts when switching conversation, and sending forgets it | done | unit |
| Dm drafts > brings back attachments with the text, in their own conversation only | missing | unit |
| Dm drafts > doesn't keep attachments past a logout | missing | unit |
| Dm drafts > putting a draft back doesn't tell the other person you're typing | missing | unit |
| Dm attachments > inserts placeholders and shows previews on paste, without uploading anything | missing | unit |
| Dm attachments > accepts dropped files of any type | missing | unit |
| Dm attachments > removing a preview also removes its placeholder from the text | missing | unit |
| Dm attachments > rejects files over the size limit | missing | unit |
| Dm attachments > uploads on send and sends the message with the real attachment URLs | missing | unit |
| Dm attachments > sends image dimensions with the upload so receivers can reserve space | missing | unit |
| Dm attachments > does not upload drafts whose placeholder was deleted before sending | missing | unit |
| Dm attachments > marks the message failed and says why when an upload fails | missing | unit |
| Dm attachments > refuses to send when the attachment links would push the message over the limit | missing | unit |
| Dm history loading > fetches the newest page exactly once when opening a chat | missing | unit |
| Dm history loading > prepends older messages above the ones already shown | missing | unit |
| Dm history loading > ignores load-older requests while one is already in flight | missing | unit |
| Dm history loading > drops messages it already has when pages overlap | missing | unit |
| Dm history loading > keeps the conversation on screen when loading older messages fails | missing | unit |
| Dm history loading > stops asking for older messages once the start of the conversation is reached | missing | unit |
| Dm contact keys > derives the conversation key from the checked key, not straight from the server | missing | unit |
| Dm contact keys > binds sender and recipient when sending and when receiving | missing | unit |
| Dm contact keys > doesn't show the safety number badge unless Settings → Privacy turns it on | done | unit |
| Dm contact keys > with Show safety numbers on, the badge opens the safety number | done | unit |
| Dm contact keys > blocks the chat when the key changed, until the user accepts it | done | unit |
| Dm emoji > the emoji button opens the picker and does not send the message | missing | unit |
| Dm emoji > inserts a picked emoji at the cursor | missing | unit |
| Dm emoji > suggests emoji for ":sm" and inserts the chosen one with Tab or Enter | missing | unit |
| Dm emoji > moves through suggestions with the arrow keys and dismisses them with Escape | missing | unit |
| Dm emoji > does not suggest for times or URLs | missing | unit |
| Dm emoji > turns a completed :shortcode: into the emoji as you type | missing | unit |
| custom emoji > turns a typed :name: into the custom emoji | missing | unit |
| custom emoji > suggests custom emoji first, with their guild | missing | unit |
| custom emoji > inserts one from the picker and sends it as &lt;:name:id> | missing | unit |
| custom emoji > on desktop, focuses the picker search so you can type straight away | missing | unit |
| on mobile > swaps the keyboard for a docked emoji panel of the keyboard's height | missing | unit |
| on mobile > goes full screen from the handle, and back | missing | unit |
| on mobile > goes full screen above the keyboard to search, and back to the panel after picking | missing | unit |
| with an on-screen keyboard > fills exactly the space above the keyboard (1px extra, hidden under it) | missing | unit |
| with an on-screen keyboard > returns to the docked size when the keyboard closes, keeping the results | missing | unit |
| with an on-screen keyboard > also returns to the docked size when the search box loses focus | missing | unit |
| with an on-screen keyboard > tapping a result does not take focus from the search box first | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > has the keyboard overlay the page before it opens, and fills the screen behind it | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > goes back to the docked size and stops overlaying when the keyboard closes | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > stops overlaying when leaving search or closing the panel | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > leaves search with the back button | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > inserts picked emoji without focusing anything (no keyboard) | missing | unit |
| with the VirtualKeyboard API (Chrome/Brave on Android) > swaps back to the keyboard from the button (now a keyboard) or by tapping the message box | missing | unit |
| Dm pins > pins and unpins from the message menu | missing | unit |
| Dm pins > shows the other person's pins live, only for this conversation | missing | unit |
| Dm pins > lists the pinned messages, decrypted, and unpins from the list | missing | unit |
| Dm pins > says why pinning failed | missing | unit |
| Dm reactions > adds an encrypted reaction bound to the message and reactor, then removes it | missing | unit |
| Dm reactions > shows the other person's reactions live, and their removal | missing | unit |
| Dm reactions > reacts from the picker and closes it | missing | unit |
| Dm reactions > reacts from the docked panel on mobile, which closes after the pick | missing | unit |
| Dm mobile message actions > reacts from the sheet and closes it | missing | unit |
| Dm mobile message actions > replies, copies (attachments as names) and deletes after confirming | missing | unit |
| Dm deleting from the hover menu > asks first, showing the message; Cancel keeps it, Delete deletes it | missing | unit |
| Dm deleting from the hover menu > deletes at once with Shift held | missing | unit |
| You blocked them (utils/blocks.js): no messages or calls until you unblock. | done | line 67 |
| A changed or invalid contact key blocks the conversation until resolved. | done | line 90 |
| Banners go under the header (when there is one), so it lines up with the list's. | partial | line 97 |
| Shrinks (the name cut with …) so a long name never pushes the buttons away. | done | line 111 |
| The "Verified / Not verified" badge, opening the safety number: only with Settings → Privacy's Show safety numbers (off by default; the keys are pinned either way). | done | line 162 |

### `components/Friends.jsx`

**done** · 268 lines · The Friends page (/dm/friends, utils/friends.js), as Discord's: your friends who are online, all of them, requests waiting either way (Accept / Decline, or Cancel), and a box to send a request by username.

Needs: `contexts.js`, `i18n/index.js`, `utils/presence.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/guild/ConfirmDialog.jsx`, `hooks/useLongPress.js`, `utils/friends.js`, `utils/personMenu.js`, `hooks/usePresence.js` and 5 more

Native: `app/src/friends.rs`, `client/src/directory/friends.rs`. `node native/compare/friends.mjs`.

Verify: `npx vitest run src/components/Friends.test.jsx`; `node e2e/friends.mjs`, `node e2e/adminmenu.mjs`, `node e2e/richpresence.mjs`, `node e2e/botdms.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.friends-action` | 80 | done | by hand |
| click | button `.friends-tab` | 132 | done | friends.mjs |
| click | button “Add friend” | 144 | done | unit |
| change | search “Search” | 161 | done | by hand |
| click, keydown | div `.friends-row` | 179 | done | friends.mjs |
| submit | form `.friends-add` | 247 | done | friends.mjs |
| change | input “Username” | 251 | done | unit |
| key | `Enter` |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Friends > shows online friends, then all of them; a row opens the DM | done | unit |
| Friends > opens on Pending when someone asked, and accepts or declines | done | unit |
| Friends > sends a request by username and says what happened | done | unit |
| Friends > lists everyone for admins only | done | unit |

### `components/Notes.jsx`

**partial** · 103 lines · Your notes (/dm/notes): a DM to yourself, end-to-end encrypted with a key only your own key pair derives (see useConversation's 'notes').

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `services/encryptionService.js`, `services/dmService.js`, `components/Icon.jsx`, `components/PaneBackButton.jsx`, `components/ChatPane.jsx`, `components/ChatSearch.jsx`, `hooks/useConversation.js`

Native: `app/src/direct.rs`. `node native/compare/direct.mjs`.

Verify: `node e2e/dmheader.mjs`, `node e2e/presence.mjs`; no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Pinned messages” | 57 | done | by hand |

### `components/group/GroupMembers.jsx`

**partial** · 286 lines · A group DM's members (from its checked membership log), with the owner's crown.

Native: `app/src/group/` (`members.rs`, `dialogs.rs`, `picture.rs`). `node native/compare/groups.mjs`. Somebody's card opens with E5; the dialogs' Cancel wasn't pressed, only Escape.

Needs: `contexts.js`, `i18n/index.js`, `utils/presence.js`, `utils/profiles.js`, `utils/errors.js`, `services/groupCrypto.js`, `services/groupKeys.js`, `components/Icon.jsx`, `hooks/useGroupPicture.js`, `components/guild/Modal.jsx`, `components/guild/ConfirmDialog.jsx`, `components/ImageCropper.jsx` and 10 more

Verify: `npx vitest run src/components/group/GroupMembers.test.jsx`; `node e2e/groupcard.mjs`, `node e2e/grouppictures.mjs`, `node e2e/dmrail.mjs`, `node e2e/groupnames.mjs` (and 10 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Close” | 128 | missing | groupcard.mjs |
| click | button “{{name}} (you) / Someone” | 138 | missing | by hand |
| click | button “Remove {{name}}” | 147 | done | by hand |
| click | button “Add people” | 168 | done | grouppictures.mjs |
| click | button “Rename” | 171 | done | grouppictures.mjs |
| click | button “Change picture” | 174 | done | grouppictures.mjs |
| click | button “Leave group” | 177 | done | groups.mjs |
| click | button “Cancel” | 189 | partial | by hand |
| click | button “Adding… / Add” | 190 | done | grouppictures.mjs |
| click | button “Cancel” | 208 | partial | by hand |
| click | button “Save” | 209 | done | grouppictures.mjs |
| change | input “Group name” | 213 | done | groupcard.mjs |
| click | button “Cancel” | 232 | partial | by hand |
| click | button “Saving… / Save” | 233 | done | grouppictures.mjs |
| click | button “Upload picture” | 244 | done | by hand |
| click | button “Remove” | 248 | done | grouppictures.mjs |
| change | file “Choose a picture for the group” | 252 | done | grouppictures.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| GroupMembers > opens someone's profile card over the chat, closed by Escape | done | unit |
| The picture dialog: a picked file in the cropper, then the cropped one ({ file, crop, preview (blob URL) }) or null to remove the picture, until saved. | done | line 47 |
| A name from someone who has left that this device never saw isn't shown (groupKeys readName). | partial | line 59 |

### `hooks/useGroupConversation.js`

**partial** · 643 lines · One group DM: its keys and checked membership (groupKeys.openGroup), history (decrypted with each message's epoch key), sending (with the current epoch, making the next one when the members changed), edits, deletes, reactions and live updates.

Needs: `i18n/index.js`, `utils/offlineMode.js`, `utils/profiles.js`, `services/offlineCopy.js`, `utils/errors.js`, `services/floatingVideo.js`, `utils/catchUp.js`, `utils/ws-client.js`, `services/encryptionService.js`, `services/keyStore.js`, `services/groupService.js`, `services/groupCrypto.js` and 8 more

Verify: no test of its own; through `src/App.test.jsx`; on screen through `node e2e/grouppictures.mjs`, `node e2e/groupcard.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Bumped by retry() (an error state's Try again): loads it again. | partial | line 70 |
| Where the unread messages started when the group opened ({ id }; useConversation's). | missing | line 75 |
| As useConversation's: whose messages these are, and whether from the offline copy (then read-only; the group itself comes from the copy's saved /group-dms/:id in offline mode). | partial | line 77 |
| The group with fresh keys (after a membership change or a new epoch). | partial | line 103 |
| A message's link previews (services/linkPreviewCrypto.js), for its stored 'content' and text, if its sender signed them: the embeds to show, or null. | missing | line 142 |
| Skip one that doesn't open. | missing | line 170 |
| A rename: the name it set ('renamedTo'; null if it doesn't check out against its sender), or a new picture ('pictureChange': 'set' or 'removed'). | done | line 193 |
| A pin (server pins.js): only who pinned which message, no content of its own. | missing | line 215 |
| The quoted message is checked against its author's signature too (the server sends what it was signed with: what it replied to, whether it's an edit); a quote that doesn't check… | missing | line 219 |
| Whatever the websocket missed (the phone asleep, a reconnect): the newest page again. | partial | line 340 |
| The same message delivered again (by its header's id) shows a warning. | partial | line 361 |
| An edit clears the previews (the server too); this device makes them again. | missing | line 431 |
| Makes and stores the link previews for this device's message 'msg' (stored as 'content'), if it can (services/linkPreviewService.js). | missing | line 436 |
| Searches the group on this device (services/searchIndex.js), as useConversation's. | missing | line 474 |
| A message's earlier versions (EditHistoryDialog), decrypted and checked like the message: { versions: [{ plaintext, unsigned?, unverified?, written\_at, edited }], edited\_at }. | missing | line 489 |

### `components/group/GroupDm.jsx`

**partial** · 201 lines · A group DM (/dm/g/:groupId): header (name, call, members), the group's call, key problems (someone's security key changed), and the chat (ChatPane over useGroupConversation).

Native: `app/src/group/mod.rs`, with what direct messages share in `app/src/talk/`. `node native/compare/groups.mjs`, `compare/groupCalls.mjs`. Cameras and screens in its call come with the next piece of E2.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `services/groupKeys.js`, `voice/callClient.js`, `components/Icon.jsx`, `components/group/GroupPicture.jsx`, `utils/groupDisplay.js`, `hooks/useCall.js`, `components/PaneBackButton.jsx`, `components/ChatPane.jsx`, `components/ChatSearch.jsx` and 3 more

Verify: `node e2e/grouppictures.mjs`, `node e2e/groupcard.mjs`, `node e2e/groupnames.mjs`, `node e2e/dmrail.mjs`; no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Start a group call” | 97 | done | by hand |
| click | button “Pinned messages” | 109 | done | by hand |
| click | button “Hide members / Show members” | 121 | done | by hand |
| click | button “Accept the new keys” | 152 | done | by hand |

### `hooks/useBotDm.js`

**partial** · 213 lines · One conversation with a bot (server/botDms.js): loads and pages its history, sends, edits and deletes your messages, applies live changes, and keeps it read while it's shown.

Needs: `services/floatingVideo.js`, `utils/catchUp.js`, `utils/ws-client.js`, `services/botDmService.js`, `hooks/useCatchUp.js`

Native: `client/src/chat/` (`With::Bot`), with what other chats share. `node native/compare/bots.mjs`. Trying again and what's missed while away are only checked in other chats (`direct.mjs`).

Verify: no test of its own; through `src/components/BotDm.test.jsx`; on screen through `node e2e/botdms.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Bumped by retry() (an error state's Try again): loads it again. | partial | line 20 |
| Where the unread messages started when the conversation opened ({ id }; useConversation's). | done | line 23 |
| Same contract as useConversation's sendMessage. | done | line 105 |
| Whatever the websocket missed (the phone asleep, a reconnect): the newest page again. | partial | line 143 |
| The server doesn't push for this conversation while it's on screen. | partial | line 154 |

### `components/BotDm.jsx`

**done** · 107 lines · A conversation with a bot (/dm/b/:dmId; server/botDms.js).

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `components/guild/ConfirmDialog.jsx`, `services/botDmService.js`, `utils/blocks.js`, `components/PaneBackButton.jsx`, `components/ChatPane.jsx`, `hooks/useBotDm.js`

Native: `app/src/bot.rs`. `node native/compare/bots.mjs`.

Verify: `npx vitest run src/components/BotDm.test.jsx`; `node e2e/botdms.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Delete conversation” | 51 | done | unit |
| click | button “Unblock” | 86 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| BotDm > says it isn't encrypted, reads the conversation, and sends text | done | unit |
| BotDm > shows what the bot sends live, and deletes the conversation after asking | done | unit |

### `hooks/useIsAdmin.js`

**missing** · 18 lines · Whether you're a global admin, for Settings' Admin and Reports pages: the server answers GET /admin only for admins (403 otherwise).

Needs: `utils/api.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

## Phase 11: Guilds: events, lists, documents

The other kinds of channel, and scheduled events. Needs phases 1, 2, 3, 4, 5, 8.

### `components/events/EventEmoji.jsx`

**missing** · 9 lines · An event's emoji (Unicode or a guild's custom one), before its name; nothing without one.

Needs: `components/MessageReactions.jsx`

Verify: `node e2e/calendar.mjs`; no test of its own; through `src/components/events/EventEditor.test.jsx`, `src/components/events/EventsDialog.test.jsx`

### `hooks/useGuildEvents.js`

**missing** · 120 lines · Gone from the list: ended or cancelled (the server deletes them).

Needs: `utils/ws-client.js`, `services/guildService.js`, `utils/eventDisplay.js`

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A guild's scheduled events you can see (soonest first, each with 'rsvp': yours), kept current by the websocket (guild\_event\_\*) and loaded again when the guild changes (what you… | missing | line 10 |
| An event you just saved (its socket event may come later). | missing | line 109 |

### `hooks/useEventHistory.js`

**missing** · 76 lines · What took place in a guild's events (the server keeps a year of it), for the calendar's past days: 'history' (occurrences, as events with status 'completed'), loaded a month at a time by 'loadRange(from, to)' (unix s; what's in the future is skipped) as the calendar shows them.

Needs: `utils/ws-client.js`, `services/guildService.js`

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

### `components/documents/DocumentCover.jsx`

**missing** · 46 lines · A document's cover image as a banner (cropped to its box): on feed cards, over the document and in the editor.

Needs: `contexts.js`, `i18n/index.js`, `hooks/useAttachmentSrc.js`, `utils/imageGallery.js`

Verify: `node e2e/docs.mjs`, `node e2e/filedrop.mjs`, `node e2e/textmenu.mjs`; no test of its own; through `src/components/documents/DocChannelView.test.jsx`, `src/components/events/EventEditor.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| key | `Enter` |  | missing | by hand |
| key | Space |  | missing | by hand |

### `components/events/EventCard.jsx`

**missing** · 54 lines · A scheduled event as a card (the events list, the editor's preview, a link's embed): its cover, when (and "in 2 hours", "happening now"), its name (opens it, with 'onOpen'), how it repeats, where, and how many answered (going, maybe, waiting); 'children' are its buttons.

Needs: `utils/dateFormat.js`, `components/Icon.jsx`, `components/events/EventEmoji.jsx`, `utils/eventRecurrence.js`, `utils/eventDisplay.js`, `components/documents/DocumentCover.jsx`

Verify: `node e2e/events.mjs`, `node e2e/calendar.mjs`, `node e2e/applinks.mjs`, `node e2e/occurrences.mjs`; no test of its own; through `src/components/events/EventEditor.test.jsx`, `src/components/events/EventsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.event-card-name` | 28 | missing | events.mjs |

### `components/events/EventCalendar.jsx`

**missing** · 199 lines · How many events a day's square lists before "+N more".

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `components/events/EventEmoji.jsx`, `utils/eventCalendar.js`, `utils/eventDisplay.js`

Verify: `node e2e/calendar.mjs`, `node e2e/calendarweek.mjs`, `node e2e/occurrences.mjs`, `node e2e/portfolio.mjs`; no test of its own; through `src/components/events/EventsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.event-calendar-day-event` | 33 | missing | calendar.mjs |
| click | button “Today” | 74 | missing | calendar.mjs |
| click | button “Previous month” | 77 | missing | by hand |
| click | button “Next month” | 80 | missing | calendar.mjs |
| click | div `.classes` | 105 | missing | by hand |
| click | button “{{date}}, {{count}} events” | 114 | missing | by hand |
| click | button “Create an event on {{date}}” | 124 | missing | by hand |
| click | button `.event-calendar-chip` | 137 | missing | calendar.mjs |
| click | button “Create Event” | 191 | missing | calendar.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| When an occurrence is, in the day's list: "20:00 – 22:00", "All day", or an all-day one's dates. | missing | line 20 |
| The Calendar tab of Events: a month of the guild's events (every occurrence of repeating ones, and greyed what took place: 'history', loaded with 'loadHistory(from, to)' for the… | missing | line 46 |

### `components/events/EventWeek.jsx`

**missing** · 192 lines · One hour's height on the week (px; the CSS's --event-week-hour matches it).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `components/events/EventEmoji.jsx`, `utils/eventCalendar.js`, `utils/eventDisplay.js`

Verify: `node e2e/calendarweek.mjs`, `node e2e/calendar.mjs`, `node e2e/occurrences.mjs`; no test of its own; through `src/components/events/EventsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Today” | 80 | missing | calendarweek.mjs |
| click | button “Previous week” | 83 | missing | by hand |
| click | button “Next week” | 86 | missing | calendarweek.mjs |
| click | button `.event-week-day` | 97 | missing | calendarweek.mjs |
| click | button `.event-calendar-chip` | 119 | missing | calendarweek.mjs |
| click | div “Create an event on {{date}}” | 148 | missing | by hand |
| click | button `.event-week-block` | 160 | missing | calendarweek.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| Where the hours open scrolled to, unless an event of the week is earlier. | missing | line 12 |
| The Week tab of Events (as Guilded's calendar had): the week of the chosen day, Monday first, all-day events along the top and the others as blocks on their hours (side by side… | missing | line 35 |
| Open on the morning, or earlier for an event before it, once per week shown. | missing | line 54 |
| Only when the week changes, not every time an event does. eslint-disable-next-line react-hooks/exhaustive-deps | missing | line 58 |

### `components/events/RsvpButton.jsx`

**missing** · 76 lines · The answers, ticked where 'current' is, then taking it back if there is one: menu items, each choosing { rsvp, occurrence }.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `components/ContextMenu.jsx`, `utils/eventDisplay.js`

Verify: `node e2e/events.mjs`; no test of its own; through `src/components/events/EventsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “RSVP: {{answer}} / RSVP” | 54 | missing | events.mjs |
| menu item | “Remove my RSVP” |  | missing | events.mjs |
| menu item | “This event ({{date}})” |  | missing | by hand |
| menu item | “All events” |  | missing | events.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| RSVP on an event (the occurrence shown: occurrenceView's), labelled with your answer to it ("Waitlisted" when you're going past its limit: 'waitlisted'). | missing | line 29 |

### `components/events/ScopeDialog.jsx`

**missing** · 57 lines · Which dates of a repeating event an edit or a cancel is for, as calendars ask: this event (the occurrence 'view', occurrenceView's), this and following ones, or all of them.

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `utils/eventDisplay.js`

Verify: `node e2e/calendarweek.mjs`, `node e2e/occurrences.mjs`; no test of its own; through `src/components/events/EventsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back” | 36 | missing | calendarweek.mjs |
| click | button `.btn` | 37 | missing | by hand |
| change | radio | 47 | missing | by hand |

### `components/events/EventEmbed.jsx`

**missing** · 119 lines · Events shown after a tap this session, so they stay shown when the list redraws.

Needs: `contexts.js`, `i18n/index.js`, `utils/privacy.js`, `utils/ws-client.js`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/eventRecurrence.js`, `utils/eventDisplay.js`, `components/events/EventCard.jsx`, `components/events/RsvpButton.jsx`

Verify: `node e2e/applinks.mjs`, `node e2e/events.mjs`; no test of its own; through `src/components/UrlPreviews.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Show” | 71 | missing | applinks.mjs |
| click | button “View” | 112 | missing | events.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| The card under a message with an event link (utils/inviteLinks eventFromUrl): the event as in the events list, with RSVP and View, only for events you can see. | missing | line 18 |

### `components/events/EventsDialog.jsx`

**missing** · 560 lines · How many of a repeating event's next dates its page lists.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `services/guildService.js`, `components/ContextMenu.jsx`, `components/guild/ConfirmDialog.jsx`, `components/events/EventEmoji.jsx` and 10 more

Verify: `npx vitest run src/components/events/EventsDialog.test.jsx`; `node e2e/occurrences.mjs`, `node e2e/events.mjs`, `node e2e/calendar.mjs`, `node e2e/applinks.mjs` (and 1 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Start” | 53 | missing | occurrences.mjs |
| click | button “End event” | 58 | missing | events.mjs |
| click | button “More” | 63 | missing | unit |
| click | button `.event-detail-date` | 132 | missing | unit |
| click | button “Event info” | 161 | missing | calendar.mjs |
| click | button “{{count}} interested / RSVPs ({{count}}) / RSVPs” | 164 | missing | unit |
| click | button “Next: {{date}}” | 193 | missing | by hand |
| click | button “Calendar / All events” | 460 | missing | unit |
| click | button “Create Event” | 465 | missing | unit |
| click | button `.settings-tab` | 487 | missing | occurrences.mjs |
| menu item | “Copy link to this date” |  | missing | unit |
| menu item | “Copy link to the series” |  | missing | unit |
| menu item | “Copy Link” |  | missing | events.mjs |
| menu item | “Edit event” |  | missing | unit |
| menu item | “Cancel event” |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| EventsDialog > has the list and the calendar in tabs | missing | unit |
| EventsDialog > creates an event on a day of the calendar | missing | unit |
| EventsDialog > shows a week of hours, and makes events on them | missing | unit |
| EventsDialog > offers no creating to those who can't make events | missing | unit |
| EventsDialog > takes an RSVP, and shows a waitlisted one | missing | unit |
| EventsDialog > asks whether an RSVP to a repeating event is for this date or all of them | missing | unit |
| EventsDialog > lists who answered what on an event's page | missing | unit |
| EventsDialog > shows one date of a repeating event, its next dates, and links to it or the series | missing | unit |
| EventsDialog > asks which dates an edit or a cancel is for | missing | unit |
| EventsDialog > greys what took place on the calendar, and shows it ended | missing | unit |
| RSVP (RsvpButton; 'waitlisted': you're going past its limit), Start or End for those who may, and the "more" button. | missing | line 46 |
| Who answered the occurrence shown (occurrenceView's), by answer: going (of its limit), the waitlist in its order, maybe, can't go. | missing | line 72 |
| Again whenever the counts change (someone answered). | missing | line 89 |
| One occurrence in full ('event': occurrenceView's, or pastView's for one that took place): cover, when, how it repeats and its next dates ('series', the event as listed, if it's… | missing | line 147 |
| The guild's events (Calendar in the channel list), in three tabs of one dialog that keeps its size: the month (EventCalendar, first, where it opens), the week (EventWeek) and the… | missing | line 206 |
| Why a link's date isn't the one shown ({ eventId, text }). | missing | line 231 |
| What's shown: the occurrence asked for, what took place then once the series has moved past it, or its current one (a cancelled date's next). | missing | line 239 |
| A link's date: which occurrence it is (or what took place then, even when the event is gone). | missing | line 262 |
| Only for a new link, not when the callbacks change. eslint-disable-next-line react-hooks/exhaustive-deps | missing | line 287 |
| An event that isn't listed may have been continued by another ("this and following"): the server answers with that one. | missing | line 291 |
| A later occurrence's count is only the server's. | missing | line 309 |
| Again when you answer, or anyone answers the series. | missing | line 325 |
| The buttons of occurrence 'shownEvent' (a view) of 'listed' (the event as listed; none for one that took place and is gone). | missing | line 350 |
| Only a date still to come is asked about; a started one is changed as a whole. | missing | line 379 |
| No bar at all when there's no button (the calendar has its own Create Event). | missing | line 456 |

### `components/events/EventEditor.jsx`

**missing** · 575 lines · The most an event's going may be capped at (as the server's).

Needs: `i18n/index.js`, `services/attachmentUpload.js`, `utils/mediaDimensions.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`, `utils/permissions.js`, `components/EmojiPicker.jsx`, `utils/reactionPickerPosition.js`, `components/events/EventEmoji.jsx`, `utils/eventRecurrence.js` and 5 more

Verify: `npx vitest run src/components/events/EventEditor.test.jsx`; `node e2e/calendar.mjs`, `node e2e/calendarweek.mjs`, `node e2e/events.mjs`, `node e2e/applinks.mjs` (and 1 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 88 | missing | calendar.mjs |
| submit | form `.vc-form` | 93 | missing | by hand |
| change | input `.form-control` | 96 | missing | by hand |
| change | input “Add a location, a link or something else” | 120 | missing | by hand |
| change | textarea “Tell people a little more about your event. Markdown, new lines and links work.” | 131 | missing | by hand |
| change | date “{{what}} date” | 152 | missing | by hand |
| change | time “{{what}} time” | 154 | missing | by hand |
| click | button “Back” | 357 | missing | unit |
| click | button “Cancel” | 358 | missing | calendar.mjs |
| click | button “Next” | 360 | missing | unit |
| click | button “Save / Create Event” | 362 | missing | unit |
| click | button `.event-editor-step` | 372 | missing | calendar.mjs |
| change | radio | 385 | missing | by hand |
| change | radio | 393 | missing | by hand |
| change | select `.form-select` | 404 | missing | by hand |
| change | input “Add a location, a link or something else” | 411 | missing | by hand |
| change | input “What's your event?” | 430 | missing | by hand |
| change | checkbox | 440 | missing | by hand |
| change | select `.form-select` | 463 | missing | by hand |
| change | textarea “Tell people a little more about your event. Markdown, new lines and links work.” | 469 | missing | by hand |
| change | checkbox | 479 | missing | by hand |
| change | number `.form-control` | 485 | missing | by hand |
| change | file “Cover image file” | 499 | missing | by hand |
| click | button “Change” | 504 | missing | by hand |
| click | button “Remove” | 505 | missing | events.mjs |
| click | button “Uploading… / Add a cover image” | 509 | missing | by hand |
| mousedown, click | button “Change / Add an emoji” | 515 | missing | calendar.mjs |
| click | button “Remove” | 526 | missing | events.mjs |
| click | button “Default colour” | 530 | missing | by hand |
| click | button `.role-color` | 540 | missing | calendar.mjs |
| change | color “Your own colour” | 552 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| EventEditor > makes an event in a voice channel, in three steps | missing | unit |
| EventEditor > caps how many can go | missing | unit |
| EventEditor > needs an end somewhere else, not a location | missing | unit |
| EventEditor > keeps a one-day all-day event one day when its date moves, late in the evening too | missing | unit |
| EventEditor > makes an all-day event today, in a colour | missing | unit |
| EventEditor > won't take an all-day event whose last day is before its first | missing | unit |
| EventEditor > goes to a step clicked at the top, not past one with something missing | missing | unit |
| EventEditor > changes just one occurrence | missing | unit |
| EventEditor > changes this and following from the date picked | missing | unit |
| EventEditor > says editing every date drops single dates' changes | missing | unit |
| Making or editing an event, in Discord's three steps: where (a voice channel you may hold one in, or somewhere else, where saying where is optional), what and when (name, all day… | missing | line 162 |
| An all-day event's dates are its maker's (allDayInputs), not this device's. | missing | line 182 |
| The emoji picker's place (its button's rect), while it's open. | missing | line 201 |
| A rule the editor can't make (a bot's) stays as it is unless another is picked. | missing | line 216 |
| What's wrong with the step, if anything. | missing | line 227 |
| All day, today will do: it only has to have its last day still to come. | missing | line 235 |
| All day, the last day follows when it would come before the first, and a one-day event stays one day (late in the evening the default start is tomorrow, so picking today would… | missing | line 262 |
| Weekdays only can't start on a weekend: back to not repeating. | missing | line 266 |
| A click outside while picking an emoji only closes the picker (so does Escape, see Modal). | missing | line 352 |
| Don't let the open picker's outside-click handler close it before this toggles. | missing | line 519 |

### `utils/taskTree.js`

**missing** · 204 lines · List channels' tasks (server/routes/guildTasks.js) as a tree: the server sends every task of a board flat ({ id, parent\_id, position, ... }); these build the tree, decide what the board shows, and where a dragged task may go.

Verify: `npx vitest run src/utils/taskTree.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| taskTree > builds the tree in sibling order | missing | unit |
| taskTree > leaves out tasks whose parent is gone | missing | unit |
| taskTree > lists rows with depth, skipping collapsed subtasks | missing | unit |
| taskTree > filters, keeping the parents of matches (dimmed) | missing | unit |
| taskTree > filters by label (any of those picked), with the other filter | missing | unit |
| taskTree > counts subtasks done at every level | missing | unit |
| taskTree > knows depths and heights | missing | unit |
| taskTree > never moves a task into itself or its subtasks, nor too deep | missing | unit |
| taskTree > works out where a drop lands | missing | unit |
| taskTree > moves locally as the server does | missing | unit |
| taskTree > applies placements from the server | missing | unit |
| taskTree > collects a subtree | missing | unit |
| taskTree > says how urgent a due date is | missing | unit |
| Only what hangs off a root (a parent cycle can't happen, but an orphan can). | missing | line 27 |
| Whether 'task' passes the board's filter: 'all', 'open' (not completed) or 'mine' (assigned to 'userId' and not completed), and, if any 'labelIds' (a Set) are picked, has one of… | missing | line 52 |
| The rows the board shows, top to bottom: [{ node, depth (top level 0), hasChildren, expanded }]. | missing | line 62 |
| Whether task 'taskId' may go under 'parentId' (null: the top level): not into itself or its own subtasks, and no deeper than MAX\_DEPTH. | missing | line 102 |
| Where dropping onto 'target' lands, for 'zone' 'before' \| 'after' \| 'inside': { parentId, beforeId } (beforeId null: last), or null if it can't go there or wouldn't move. | missing | line 113 |
| The tasks after moving 'taskId' under 'parentId' just before 'beforeId' (as the server does: that parent's subtasks are numbered again). | missing | line 147 |
| A due date's urgency: 'overdue' (before today), 'today', 'soon' (the next 2 days) or null. | missing | line 188 |

### `utils/taskLabels.js`

**missing** · 37 lines · A list channel's labels (server/routes/guildTasks.js): names unique per list (whatever their case), colours RGB integers like roles'.

Needs: `utils/permissions.js`

Verify: `npx vitest run src/utils/taskLabels.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| task labels > sorts by name, ignoring case and accents | missing | unit |
| task labels > finds a task's labels, skipping deleted ones | missing | unit |
| task labels > picks the first swatch not in use, as the server does | missing | unit |
| task labels > matches names whatever their case and spacing | missing | unit |
| The colour a new label would get: the first swatch the list doesn't use yet (the server picks the same way when none is sent). | missing | line 22 |
| The label with this name (any case), if the list has one. | missing | line 29 |

### `components/guild/TaskBits.jsx`

**missing** · 95 lines · Small pieces of a task drawn on the board (ListChannelView) and in its details (TaskDetail).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `utils/taskTree.js`, `utils/taskLabels.js`

Verify: `node e2e/tasklabels.mjs`, `node e2e/lists.mjs`; no test of its own; through `src/components/guild/ListChannelView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, pointerdown | button “Mark "{{title}}" not done / Mark "{{title}}" done” | 39 | missing | by hand |
| click | button “Remove {{name}}” | 64 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Due date chip: red when overdue, yellow today or in the next two days. | missing | line 11 |

### `components/guild/TaskLabelPicker.jsx`

**missing** · 247 lines · Changing a label's name and colour (for every task that has it), or deleting it.

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `utils/permissions.js`, `components/guild/ConfirmDialog.jsx`, `utils/taskLabels.js`, `components/guild/TaskBits.jsx`

Verify: `node e2e/tasklabels.mjs`; no test of its own; through `src/components/guild/ListChannelView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| submit | form `.task-label-editor` | 44 | missing | tasklabels.mjs |
| click | button “Edit label” | 45 | missing | by hand |
| change | input `.form-control` | 50 | missing | tasklabels.mjs |
| click | button `.task-label-swatch` | 63 | missing | tasklabels.mjs |
| change | color “Any colour” | 78 | missing | by hand |
| click | button “Delete” | 94 | missing | by hand |
| click | button “Cancel” | 95 | missing | by hand |
| change, keydown | input “Find or create a label” | 195 | missing | tasklabels.mjs |
| change | checkbox | 211 | missing | by hand |
| click | button “Edit {{name}}” | 215 | missing | by hand |
| click | button “Create” | 231 | missing | by hand |
| listens | `pointerdown` on document |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Choosing a task's labels from its list's: tick to add, untick to take off; typing a name the list doesn't have offers to create it (with the next unused colour), and the pencil… | missing | line 117 |
| Its own button toggles it (closing here would only open it again). | missing | line 129 |

### `components/guild/TaskDetail.jsx`

**missing** · 619 lines · Plain text drawn like a message (markdown, mentions, emoji).

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/ws-client.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `services/guildService.js`, `components/guild/ConfirmDialog.jsx`, `components/MessageList.jsx`, `utils/taskTree.js` and 3 more

Verify: `node e2e/lists.mjs`, `node e2e/tasklabels.mjs`; no test of its own; through `src/components/guild/ListChannelView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Edit comment” | 132 | missing | by hand |
| click | button “Delete comment” | 137 | missing | by hand |
| change, keydown | textarea “Edit comment” | 145 | missing | by hand |
| click | button “Cancel” | 164 | missing | by hand |
| click | button “Save” | 165 | missing | lists.mjs |
| submit | form `.task-comment-form` | 179 | missing | by hand |
| change, keydown | textarea “Write a comment” | 180 | missing | lists.mjs |
| change | input “Search members” | 234 | missing | by hand |
| change | checkbox | 248 | missing | by hand |
| click | button “Close task” | 362 | missing | lists.mjs |
| click | button “Open the parent task” | 366 | missing | by hand |
| click | button “Delete task” | 373 | missing | lists.mjs |
| change, blur, keydown | textarea “Task title” | 383 | missing | by hand |
| click | button “Unassign {{name}}” | 420 | missing | by hand |
| click | button “Assign me” | 434 | missing | by hand |
| click | button “Assign” | 438 | missing | lists.mjs |
| click | button “Add labels” | 464 | missing | tasklabels.mjs |
| change | date “Due date” | 486 | missing | lists.mjs |
| click | button “Clear” | 494 | missing | by hand |
| click | button “Edit / Add” | 506 | missing | lists.mjs |
| change, keydown | textarea “Description” | 513 | missing | lists.mjs |
| click | button “Cancel” | 535 | missing | by hand |
| click | button “Save” | 545 | missing | lists.mjs |
| click | button `.task-subtask-title` | 564 | missing | by hand |
| submit | form `.task-inline-form` | 571 | missing | by hand |
| change | input “New subtask title” | 572 | missing | by hand |
| key | `Enter` |  | missing | by hand |
| key | `Escape` |  | missing | by hand |
| listens | `pointerdown` on document |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A task's details, beside the board (a full-screen panel on a phone): completion, title, assignees, labels, due date, description, subtasks and comments. | missing | line 268 |
| Someone else's change arrives: show it (unless it's being edited here). | missing | line 286 |
| Escape closes the panel (when nothing inside it handled it first). | missing | line 292 |

### `components/guild/TaskLabelFilter.jsx`

**missing** · 80 lines · The board toolbar's label filter: tasks with any of the picked labels (with the All / Open / Assigned to me filter).

Needs: `i18n/index.js`, `components/Icon.jsx`, `components/guild/TaskBits.jsx`

Verify: `node e2e/tasklabels.mjs`; no test of its own; through `src/components/guild/ListChannelView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Labels: / Labels” | 42 | missing | tasklabels.mjs |
| change | checkbox | 62 | missing | by hand |
| click | button “Show all tasks” | 71 | missing | by hand |
| listens | `pointerdown` on document |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

### `hooks/useTaskBoard.js`

**missing** · 196 lines · One list channel's tasks (flat, as the server sends them; utils/taskTree builds the tree) and labels (by name), kept current by the websocket (guild\_task\_\* events) and loaded again after a reconnect.

Needs: `utils/ws-client.js`, `services/guildService.js`, `utils/taskTree.js`, `utils/taskLabels.js`

Verify: no test of its own; through `src/components/guild/ListChannelView.test.jsx`; on screen through `node e2e/lists.mjs`, `node e2e/tasklabels.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The board being shown, so a late response for a previous one is ignored. | missing | line 29 |
| After being offline, events may have been missed. | missing | line 63 |

### `components/guild/ListChannelView.jsx`

**missing** · 424 lines · Label chips on a row before "+N": beside the title on a computer, on a second line on a phone.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `utils/permissions.js`, `hooks/usePointerDrag.js`, `utils/taskTree.js`, `utils/taskLabels.js`, `components/guild/TaskBits.jsx`, `components/guild/TaskDetail.jsx`, `components/guild/TaskLabelFilter.jsx` and 1 more

Verify: `npx vitest run src/components/guild/ListChannelView.test.jsx`; `node e2e/lists.mjs`, `node e2e/tasklabels.mjs`, `node e2e/portfolio.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown, contextmenu | li `.classes` | 237 | missing | by hand |
| click, keydown | div “Open task {{title}}” | 248 | missing | by hand |
| click | button “Hide subtasks of {{title}} / Show subtasks of {{title}}” | 263 | missing | by hand |
| click | button “Add a subtask to {{title}}” | 296 | missing | by hand |
| submit | form `.task-inline-form` | 320 | missing | by hand |
| change, keydown, blur | input “New subtask of {{title}}” | 321 | missing | by hand |
| click | button `.task-filter` | 355 | missing | lists.mjs |
| submit | form `.task-add` | 371 | missing | by hand |
| change | input “New task title” | 373 | missing | unit |
| key | `Enter` |  | missing | unit |
| key | Space |  | missing | by hand |
| key | `Escape` |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ListChannelView > shows the tasks as a tree, with subtask progress | missing | unit |
| ListChannelView > adds tasks and completes them | missing | unit |
| ListChannelView > filters to open tasks and to what is assigned to you | missing | unit |
| ListChannelView > is read-only without Edit Tasks | missing | unit |
| ListChannelView > applies live changes from others | missing | unit |
| ListChannelView > opens a task from ?task=, with its details and comments | missing | unit |
| ListChannelView > assigns people from the picker | missing | unit |
| labels > shows up to three beside the title, by name, then +N | missing | unit |
| labels > go on a second line on a phone, with the due date | missing | unit |
| labels > filter the board, keeping a match's parent | missing | unit |
| labels > are picked, created, renamed and deleted from a task's details | missing | unit |
| labels > follow live changes, and a deleted label leaves every task | missing | unit |
| labels > can't be changed without Edit Tasks | missing | unit |
| A list channel's page (Guilded's lists): its tasks as a tree with checkboxes, assignees, due dates, labels and subtask progress; filters (all, open, assigned to me; by label);… | missing | line 37 |
| A linked task that's gone (deleted, or not on this board): close it once loaded. | missing | line 89 |
| Scrolls the board when dragging near its top or bottom edge. | missing | line 182 |

### `hooks/useDocuments.js`

**missing** · 166 lines · Document channels: the feed (useDocumentFeed) and one open document (useDocument), kept current by the websocket.

Needs: `utils/errors.js`, `utils/ws-client.js`, `services/guildService.js`

Verify: no test of its own; through `src/components/documents/DocChannelView.test.jsx`; on screen through `node e2e/docs.mjs`, `node e2e/docslive.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Adds or removes your 'emoji' on 'target' (a document); the change arrives through 'apply' (also used for websocket events, so it's never counted twice). | missing | line 17 |
| The channel's documents (cards, newest first). | missing | line 43 |
| A reply's document isn't in the event: the counts are fetched again. | missing | line 99 |
| One document, content and all (null while loading; 'missing' once it's gone or can't be seen). | missing | line 131 |

### `documents/documentText.js`

**missing** · 33 lines · Documents' markdown (see remarkDocument) as a syntax tree (mdast), parsed exactly as the document page renders it.

Needs: `utils/remarkDiscord.js`

Verify: no test of its own; through `src/components/documents/DocChannelView.test.jsx`, `src/documents/documentMarkdown.test.js`; on screen through `node e2e/docs.mjs`, `node e2e/docslive.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A document's start as one line of plain text for its feed card: no markup, images or links' addresses; blocks become spaces. | missing | line 18 |

### `documents/documentSchema.js`

**missing** · 153 lines · The document editor's schema: what markdown (documents' flavour, see remarkDocument) can hold, and nothing more, so every document saves as markdown with nothing lost.

Verify: no test of its own; through `src/documents/documentCollab.test.js`, `src/documents/documentMarkdown.test.js`; on screen through `node e2e/docslive.mjs`, `node e2e/docs.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A link's address if it's safe to put in the page: http(s), mailto, or relative (no scheme), as the read view's react-markdown allows; otherwise null. | missing | line 8 |
| In the order markdown nests them when they overlap (code innermost). | missing | line 114 |
| (A pasted link to anything else is kept as its text; one already in a document, from its markdown or a collaborator, is drawn without its address.) | missing | line 119 |

### `documents/documentSerializer.js`

**missing** · 80 lines · The editor's ProseMirror document -> its markdown (documentMarkdown.js parses it back).

Needs: `documents/documentSchema.js`

Verify: no test of its own; through `src/documents/documentMarkdown.test.js`; on screen through `node e2e/docslive.mjs`, `node e2e/docs.mjs`

### `documents/documentMarkdown.js`

**missing** · 123 lines · A document's markdown &lt;-> the editor's ProseMirror document.

Needs: `documents/documentText.js`, `documents/documentSchema.js`, `documents/documentSerializer.js`

Verify: `npx vitest run src/documents/documentMarkdown.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| document markdown > keeps every kind of block through the editor | missing | unit |
| document markdown > reads what it writes the same way (a second save changes nothing) | missing | unit |
| document markdown > reads underline and bold apart, as messages do | missing | unit |
| document markdown > nests lists and keeps checklist state | missing | unit |
| document markdown > starts an empty document with one paragraph | missing | unit |
| document markdown > keeps raw HTML as text | missing | unit |
| documentExcerpt > is the start of the text without markup | missing | unit |
| documentExcerpt > cuts long text with an ellipsis | missing | unit |

### `documents/editorSetup.js`

**missing** · 404 lines · The document editor's behaviour (DocumentEditor draws it): Word-like keyboard shortcuts and toolbar commands, plus markdown typed as you'd type it in a message ('# ', '- ', '\*\*x\*\*') turning into the formatting at once.

Needs: `i18n/index.js`, `utils/privacy.js`, `services/attachmentCrypto.js`, `services/attachmentCache.js`, `utils/imageGallery.js`, `utils/linkPreviews.js`, `spellcheck/spellcheckPlugin.js`, `documents/documentSchema.js`

Verify: `npx vitest run src/documents/editorSetup.test.js`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| listens | `mousedown` on this.checkbox |  | missing | by hand |
| listens | `click` on this.checkbox |  | missing | by hand |
| listens | `click` on this.show |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| typing markdown in the document editor > turns block markers into headings, lists, quotes and code | missing | unit |
| typing markdown in the document editor > makes a checklist item from [ ] in a list | missing | unit |
| typing markdown in the document editor > turns closing markers into formatting, keeping what came before | missing | unit |
| typing markdown in the document editor > makes a rule from --- and carries on below it | missing | unit |
| document editor commands > bolds the selection | missing | unit |
| document editor commands > toggles a checklist on and off | missing | unit |
| document editor commands > quotes and unquotes | missing | unit |
| document editor commands > inserts a table with a header row | missing | unit |
| document editor commands > links the selection | missing | unit |
| document editor commands > ticks a checklist item with its box | missing | unit |
| link addresses > only http(s), mailto and relative addresses are safe | missing | unit |
| link addresses > draws a link to anything else without its address, keeping it in the markdown | missing | unit |
| link addresses > won't paste one or add one from the toolbar | missing | unit |
| other sites' pictures in the editor > load at once by default, without a referrer | missing | unit |
| other sites' pictures in the editor > wait for Show while "Show link previews" is off, so the site learns nothing first | missing | unit |
| Makes the selected list items a checklist (or ordinary items again); outside a list, starts one. | missing | line 71 |
| A link on the selection ('href'), or the link's text inserted where there's no selection; null 'href' takes the link off. | missing | line 121 |
| The match ends with the character being typed, which isn't in the document yet. | missing | line 187 |
| The rule, and a paragraph after it to carry on in. | missing | line 220 |
| A checklist item: a real checkbox before its text (click to tick it). | missing | line 295 |
| An image: an encrypted upload is shown decrypted; other sites' images without a referrer, and while Settings → Privacy's "Show link previews" is off, only after Show (as… | missing | line 338 |
| Show's own clicks, not the editor's (which would select the picture instead). | missing | line 394 |

### `documents/collabCursors.js`

**missing** · 74 lines · The other editors' cursors and selections in a document being edited live (documentCollab.js), each person in one of COLOURS colours ('--vc-collab-&lt;n>'), a caret with their name over it and their selection shaded.

Needs: `i18n/index.js`, `utils/profiles.js`

Verify: no test of its own; through `src/documents/documentCollab.test.js`; on screen through `node e2e/docslive.mjs`, `node e2e/docs.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A transaction giving the cursors (positions in 'state''s document) in place of the old ones. | missing | line 72 |

### `documents/documentCollab.js`

**missing** · 401 lines · Editing a document live with everyone else editing it (the server's side, the authority, is server/documentCollab.js): ProseMirror's collab model.

Needs: `utils/errors.js`, `utils/ws-client.js`, `services/guildService.js`, `documents/documentSchema.js`, `documents/documentMarkdown.js`, `documents/collabCursors.js`

Verify: `npx vitest run src/documents/documentCollab.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| live document editing > starts the session from the document when there is none | missing | unit |
| live document editing > brings two editors typing at once to the same document | missing | unit |
| live document editing > shows the others' cursors, kept in place as the document changes | missing | unit |
| live document editing > joins again after the session is lost, keeping unsent changes made on the same document | missing | unit |
| After a send, the steps come back over the websocket; without them by then, they're fetched. | missing | line 31 |
| Marks a transaction as someone else's steps (or a reload), so it isn't sent back. | missing | line 35 |
| Starts editing 'document' ({ id, content, version }) live in 'view' (made from its content, not editable yet). | missing | line 43 |
| The document at the version this editor has (without its own unconfirmed steps), to tell whether those can be kept after joining again. | missing | line 61 |
| The last request failed for want of a connection (retried until one goes through). | missing | line 72 |
| Places every editor's cursor again (after joining, or when one moved). | missing | line 108 |
| A session to start comes from the document as it is now (asked for when there's none). | missing | line 123 |
| Unconfirmed changes from before go on again if they were made on this same document. | missing | line 159 |
| Once joined (send waits while joining): what's kept goes, and this editor's cursor. | missing | line 185 |
| Someone's steps, 'from' the version they start at (already-had ones are skipped). | missing | line 210 |
| Can't happen while in step with the server; if it does, start again from its copy. | missing | line 219 |
| Refused (too long, or not fitting the document): this editor's unconfirmed changes go. | missing | line 277 |
| This editor's selection, mapped back to the server's version (before its own unconfirmed steps); also a heartbeat. | missing | line 292 |
| Replaced by a whole-document save: what's unconfirmed here can't go on top of it. | missing | line 343 |
| After every transaction in the view. | missing | line 371 |
| Draws the others' cursors again (their names changed: a profile loaded). | missing | line 397 |

### `components/documents/DocumentEditor.jsx`

**missing** · 575 lines · A title being typed in a live document goes to the others after this pause.

Needs: `i18n/index.js`, `utils/profiles.js`, `services/dmService.js`, `services/attachmentUpload.js`, `utils/mediaDimensions.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `services/guildService.js`, `components/guild/ConfirmDialog.jsx`, `services/attachmentCache.js`, `components/documents/DocumentCover.jsx` and 5 more

Verify: `node e2e/docslive.mjs`, `node e2e/docs.mjs`, `node e2e/filedrop.mjs`, `node e2e/textmenu.mjs`; no test of its own; through `src/components/documents/DocChannelView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button “{{label}} ({{keys}})” | 75 | missing | by hand |
| change | checkbox | 395 | missing | by hand |
| click | button “Done” | 409 | missing | docslive.mjs |
| click | button “Cancel” | 415 | missing | textmenu.mjs |
| click | button “Publish” | 420 | missing | docslive.mjs |
| change | select “Text style” | 427 | missing | by hand |
| submit | form `.doc-link-form` | 481 | missing | by hand |
| change, keydown | input “Link address” | 482 | missing | by hand |
| change | file “Image file” | 494 | missing | docs.mjs |
| change | file “Cover image file” | 495 | missing | docs.mjs |
| click | button “Dismiss” | 501 | missing | by hand |
| click | button “Change cover” | 512 | missing | by hand |
| click | button “Remove cover” | 513 | missing | by hand |
| click, dragover, dragleave, drop | button “Add a cover image” | 517 | missing | filedrop.mjs |
| change, blur, keydown | textarea “Title” | 540 | missing | docslive.mjs |
| key | `Escape` |  | missing | by hand |
| key | `Enter` |  | missing | by hand |
| listens | `beforeunload` on window |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| An image file, uploaded encrypted like a message attachment; its URL (with the key) is what the document stores. | missing | line 59 |
| While dragging, only the types of the files can be read. | missing | line 70 |
| Keep the editor's selection: run without taking focus. | missing | line 82 |
| A title typed but not yet sent (the others' titles don't replace it meanwhile). | missing | line 145 |
| The ProseMirror view, made once; the toolbar redraws on every change. | missing | line 167 |
| Made once. eslint-disable-next-line react-hooks/exhaustive-deps | missing | line 240 |
| The others' carets carry their names: someone not known here yet (an account made since the app loaded the directory) is looked up, and the carets redrawn as names change. | missing | line 244 |
| Live: the title goes to the others once typing pauses (an empty one isn't sent). | missing | line 258 |
| Ctrl/⌘+S publishes a new document (a live one saves itself: only a title waiting to be sent goes now). | missing | line 349 |

### `components/documents/DocChannelView.jsx`

**missing** · 424 lines · The editor (ProseMirror, tables, markdown) is only loaded once someone writes.

Uses, from later phases: `hooks/useChannel.js` (12). Leave those parts out until then.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `services/guildService.js`, `utils/permissions.js`, `components/guild/ConfirmDialog.jsx`, `emoji/emojiContext.js`, `components/EmojiPicker.jsx` and 12 more

Verify: `npx vitest run src/components/documents/DocChannelView.test.jsx`; `node e2e/docs.mjs`, `node e2e/docslive.mjs`, `node e2e/textmenu.mjs`, `node e2e/filedrop.mjs` (and 6 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Open {{title}}” | 66 | missing | by hand |
| click | button “New document” | 109 | missing | unit |
| mousedown, click | button “Add reaction” | 168 | missing | unit |
| click | button “Back to all documents” | 207 | missing | by hand |
| click | button “All documents” | 289 | missing | docs.mjs |
| click | button “Document” | 294 | missing | unit |
| click | button “Replies” | 297 | missing | docs.mjs |
| click | button `.btn` | 306 | missing | docs.mjs |
| click | button “Delete document” | 311 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| document channels > shows the feed, newest first, with excerpts and reply counts, and marks the channel read | missing | unit |
| document channels > offers New document only with Create Documents | missing | unit |
| document channels > keeps the feed current | missing | unit |
| document channels > reacts to a document from its card without opening it | missing | unit |
| document channels > offers no new reactions on cards without Add Reactions | missing | unit |
| document channels > opens a document with its replies, and reacts to it | missing | unit |
| document channels > opens a document's cover in the image viewer, but a feed card's opens the document | missing | unit |
| document channels > writes a new document and opens it | missing | unit |
| document channels > offers Edit on someone else's document once it's open to editing, but not Delete | missing | unit |
| document channels > edits live: joins the session, shows who else is there and their changes, and sends the title | missing | unit |
| A document in the feed: its cover (if any), title, who wrote it, how it starts, reactions (which can be toggled and added from here) and replies. | missing | line 56 |
| Reactions under a document: its chips, and a button for the picker (floating on a computer, docked in the keyboard's place on a phone). | missing | line 140 |
| One document: the page itself (cover, title, byline, text, reactions) and its replies, an ordinary chat beside it (on a phone, a tab). | missing | line 192 |
| As the server's (routes/guildDocuments.js): its author with Create Documents, or Manage Messages, manage it; anyone with Create Documents edits it once it's open to editing. | missing | line 213 |
| Holding a picture (a cover, one in a document or the editor) opens its menu on a phone. | missing | line 343 |

## Phase 12: Guilds: text channels, members, roles, settings

Guilds, their channels and everything set in them. Needs phases 1, 2, 3, 5, 8, 9, 11.

### `components/guild/AddGuildDialog.jsx`

**done** · 83 lines · The rail's "+": create a guild, or join one with an invite link.

Needs: `contexts.js`, `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`

Native: `app/src/guild_dialogs.rs`. `node native/compare/rail.mjs`.

Verify: no test of its own; through `src/components/Sidebar.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| submit | form `.vc-form` | 49 | done | by hand |
| change | input “Guild name” | 52 | done | by hand |
| submit | form `.vc-form` | 65 | done | by hand |
| change | input “https://app.voicaw.com/invite/hTKzmak or hTKzmak” | 68 | done | by hand |

### `components/guild/GuildMenu.jsx`

**partial** · 122 lines · A guild's menu on the rail (right-click its icon, or touch and hold on a phone): the guild menu's options that aren't about channels: Mark As Read, Invite People, Mute Guild (for how long) or Unmute, Notification Settings (your level for the guild), Guild Settings, Audit Log, Copy Link, Copy Guild ID and Leave Guild, each as your permissions allow.

Needs: `contexts.js`, `i18n/index.js`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/copyId.js`, `utils/channelMutes.js`, `utils/permissions.js`, `utils/levels.js`, `components/ContextMenu.jsx`

Native: `app/src/guild_menus.rs`. `node native/compare/rail.mjs`. Guild Settings, Leaderboard and Audit Log come with what they open (E3).

Verify: no test of its own; through `src/components/Sidebar.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Mark As Read” |  | done | by hand |
| menu item | “Invite People” |  | done | by hand |
| menu item | “Unmute Guild” |  | done | by hand |
| menu item | “Mute Guild” |  | done | by hand |
| menu item | “Notification Settings” |  | done | by hand |
| menu item | “Guild Settings” |  | missing | by hand |
| menu item | “Leaderboard” |  | missing | by hand |
| menu item | “Audit Log” |  | missing | by hand |
| menu item | “Copy Link” |  | done | by hand |
| menu item | “Leave Guild” |  | done | by hand |

### `utils/guildFolders.js`

**done** · 163 lines · Guild folders in the rail (as Discord's): the rail is a list of items, each a guild or a folder of guilds, saved as the order of every guild plus the folders (PUT /guilds-order).

Needs: `utils/server.js`

Native: `client/src/guilds/rail.rs`, `app/src/rail/guilds.rs`, `app/src/rail/dragging.rs`. `cargo test -p voicaw-client guilds::`, `node native/compare/guilds.mjs`, `node native/compare/rail.mjs`. Which folders are open is in the settings of this device, for every server together: their ids are random.

Verify: `npx vitest run src/utils/guildFolders.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| buildRail > puts each folder where its first guild is | done | unit |
| buildRail > shows a folder with one guild left as that guild | done | unit |
| buildRail > round-trips through the saved layout | done | unit |
| folderLabel > is the name, or the guilds’ names | done | unit |
| dropTarget > combines on a guild’s middle, and goes between near its edges | done | unit |
| dropTarget > goes into folders | done | unit |
| dropTarget > only goes between rows when dragging a folder | done | unit |
| applyDrop > makes a folder from a guild dropped on another | done | unit |
| applyDrop > adds a guild to a folder and takes one out | done | unit |
| applyDrop > moves a folder whole | done | unit |
| applyDrop > says when nothing moved | done | unit |
| The rail's items from the guilds (in rail order) and the folders ({ id, name, color, guildIds }). | done | line 11 |
| Where a dragged item would land, from the rail's rows as drawn and the pointer's height 'y'. | done | line 53 |
| The items after dropping the item 'key' at 'target' (dropTarget's), or null if nothing moved. | done | line 79 |
| A guild inside a folder: in the folder beside it (a folder dragged there goes beside the folder instead). | done | line 117 |
| Which folders are open on this device (as Discord, not synced): a Set of ids. | done | line 143 |
| Private mode or storage off: it just isn't remembered. | n/a (browser) | line 160 |

### `components/guild/FolderMenu.jsx`

**done** · 44 lines · A guild folder's menu on the rail (right-click it, or touch and hold on a phone), as Discord's: Mark Folder As Read (every unread channel in its guilds), Folder Settings ('onSettings': the rail's dialog, since the menu closes on a pick) and Ungroup (its guilds back on the rail).

Needs: `contexts.js`, `i18n/index.js`, `services/guildService.js`, `components/ContextMenu.jsx`, `utils/guildFolders.js`

Native: `app/src/guild_menus.rs`. `node native/compare/rail.mjs`.

Verify: no test of its own; through `src/components/Sidebar.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Mark Folder As Read” |  | done | by hand |
| menu item | “Folder Settings” |  | done | by hand |
| menu item | “Ungroup Folder” |  | done | by hand |

### `components/guild/FolderSettingsDialog.jsx`

**done** · 78 lines · A guild folder's name and colour (as Discord's Folder Settings).

Needs: `contexts.js`, `i18n/index.js`, `components/guild/Modal.jsx`, `utils/permissions.js`

Native: `app/src/guild_dialogs.rs`, `app/src/colour_picker.rs`. `node native/compare/rail.mjs`. Any other colour is picked in the dialog itself: a browser has a window for it.

Verify: `node e2e/guildfolders.mjs`; no test of its own; through `src/components/Sidebar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 31 | done | by hand |
| click | button “Save” | 32 | done | guildfolders.mjs |
| submit | form `.vc-form` | 36 | done | by hand |
| change | input `.form-control` | 38 | done | by hand |
| click | button “Default” | 49 | done | by hand |
| click | button `.role-color` | 59 | done | guildfolders.mjs |
| change | color “Custom colour” | 71 | done | by hand |

### `components/guild/InviteDialog.jsx`

**done** · 112 lines · "Invite people": makes a link straight away (7 days, any number of uses, like Discord), with settings for a different one, and the guild's vanity URL if it has one.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`

Native: `app/src/guild_dialogs.rs`. `node native/compare/rail.mjs`.

Verify: no test of its own; through `src/components/Sidebar.test.jsx`, `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| focus | input `.form-control` | 71 | done | by hand |
| click | button “Copied / Copy” | 72 | done | by hand |
| focus | input `.form-control` | 82 | done | by hand |
| click | button “Copied / Copy” | 83 | done | by hand |
| change | select `.form-select` | 94 | done | by hand |
| change | select `.form-select` | 100 | done | by hand |
| click | button “Generate a new link” | 105 | done | by hand |

### `utils/auditLog.js`

**missing** · 260 lines · How the guild audit log (server/auditLog.js) reads: a sentence per entry, and lines for what changed.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/permissions.js`, `emoji/customEmoji.js`

Verify: `npx vitest run src/utils/auditLog.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| audit log wording > says who deleted whose message, and where | missing | unit |
| audit log wording > names a webhook acting with its token | missing | unit |
| audit log wording > lists what changed | missing | unit |
| audit log wording > says how the vanity invite changed | missing | unit |
| audit log wording > says what the owner cleared | missing | unit |
| audit log wording > labels every permission, and every filter has actions | missing | unit |
| What the owner can clear (server/auditLog.js CLEAR\_CHOICES): entries older than these days, 0 all. [days, label, the question asked first] | missing | line 34 |
| What changed, as lines of text ("Name: old → new", "Granted: Kick Members", ...). | missing | line 184 |

### `components/guild/AuditLogDialog.jsx`

**missing** · 175 lines · The guild's audit log (View Audit Log; server/auditLog.js): who did what, newest first, filtered by who did it and what kind of thing, a page at a time.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `services/guildService.js`, `components/guild/ConfirmDialog.jsx`, `utils/auditLog.js`

Verify: `node e2e/auditlog.mjs`, `node e2e/vanity.mjs`; no test of its own; through `src/components/Sidebar.test.jsx`, `src/components/guild/GuildSidebar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select “Filter by member” | 84 | missing | auditlog.mjs |
| change | select “Filter by action” | 93 | missing | auditlog.mjs |
| click | button “Loading… / Load more” | 142 | missing | by hand |
| change | select “Entries to clear” | 152 | missing | auditlog.mjs |
| click | button “Clear” | 155 | missing | auditlog.mjs |

### `components/guild/LeaderboardDialog.jsx`

**missing** · 63 lines · The guild's leaderboard (levels on): its members by XP, most first, with their rank, level and (unless the guild counts levels only) XP.

Needs: `i18n/index.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `services/guildService.js`, `utils/levels.js`

Verify: `node e2e/levels.mjs`; no test of its own; through `src/components/Sidebar.test.jsx`, `src/components/guild/GuildSidebar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Load more” | 56 | missing | by hand |

### `hooks/useRailDrag.js`

**done** · 94 lines · Dragging guilds and folders in the rail (utils/guildFolders.js), on usePointerDrag: between items, a guild onto another to make a folder, into a folder or out of one, a folder whole.

Needs: `utils/guildFolders.js`, `hooks/usePointerDrag.js`

Native: `app/src/rail/dragging.rs`. `node native/compare/rail.mjs`.

Verify: no test of its own; through `src/components/Sidebar.test.jsx`; on screen through `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A touch held down: the long press (or drag) handles it, not the browser's link menu. | n/a (phone) | line 80 |

### `components/guild/RolesSettings.jsx`

**done** · 265 lines · Guild Settings → Roles: the roles top to bottom (drag, or the arrows, to reorder; @everyone always last), "Create Role", and an editor for the selected one: name, colour, "display separately", permissions.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/permissions.js`

Native: `app/src/guild_settings/roles.rs`, `app/src/colour_row.rs`, `client/src/guilds/roles.rs`. `node native/compare/guild-roles.mjs`.

Verify: `node e2e/roles.mjs`, `node e2e/guildsettings.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Create Role” | 83 | done | roles.mjs |
| dragstart, dragend, dragover, drop | li `.roles-list-item` | 93 | done | roles.mjs |
| click | button `.roles-list-select` | 111 | done | roles.mjs |
| click | button “Move {{name}} up” | 119 | done | by hand |
| click | button “Move {{name}} down” | 122 | done | by hand |
| change | input `.form-control` | 144 | done | by hand |
| click | button “Default colour” | 155 | done | by hand |
| click | button `.role-color` | 165 | done | by hand |
| change | color “Custom colour” | 178 | done | by hand |
| change | checkbox | 189 | done | by hand |
| change | checkbox | 196 | done | by hand |
| change | checkbox | 216 | done | by hand |
| click | button “Delete role” | 237 | done | by hand |
| click | button “Reset” | 252 | done | by hand |
| click | button “Save changes” | 255 | done | roles.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| You can switch off anything on a role below you, but only switch on what you have. | done | line 212 |

### `components/guild/EmojiSettings.jsx`

**missing** · 155 lines · The server shrinks what's uploaded (to 128×128), so the original can be big.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `emoji/customEmoji.js`

Verify: `node e2e/emoji.mjs`, `node e2e/emojicopy.mjs`, `node e2e/joinemoji.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change, blur, keydown | input “Name of :{{name}}:” | 34 | missing | by hand |
| click | button “Delete :{{name}}:” | 52 | missing | by hand |
| click | button “Upload Emoji” | 114 | missing | by hand |
| change | file “Emoji images” | 128 | missing | emoji.mjs |
| key | `Enter` |  | missing | by hand |
| key | `Escape` |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The list with who added each; fetched again whenever the guild's emoji change. | missing | line 82 |

### `components/guild/SoundboardSettings.jsx`

**missing** · 232 lines · The emoji picker by a button, while 'picking' (its rect) is set.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/EmojiPicker.jsx`, `components/MessageReactions.jsx`, `voice/soundboard.js`, `voice/soundClip.js`, `utils/reactionPickerPosition.js`

Verify: `node e2e/soundboard.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button `.soundboard-settings-emoji` | 43 | missing | soundboard.mjs |
| change, pointerup, keyup, blur | range | 63 | missing | by hand |
| click | button “Preview {{name}} (only you hear it)” | 95 | missing | by hand |
| change, blur, keydown | input “Name of {{name}}” | 109 | missing | by hand |
| click | button “Remove emoji” | 132 | missing | by hand |
| click | button “Delete {{name}}” | 136 | missing | by hand |
| click | button “Uploading {{current}} of {{total}}… / Upload sounds” | 195 | missing | soundboard.mjs |
| change | file “Sound file” | 207 | missing | soundboard.mjs |
| key | `Enter` |  | missing | by hand |
| key | `Escape` |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Don't let the open picker's outside-click handler close it before this toggles. | missing | line 49 |
| Guild Settings → Soundboard (Manage Emoji): the guild's sounds, added from files (several at once, each uploaded as soon as it's picked, named after its file, and cut to 5.2… | missing | line 155 |

### `components/guild/LevelSettings.jsx`

**missing** · 179 lines · A whole number from an input (empty or nonsense: null).

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/levels.js`

Verify: `node e2e/levels.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | input `.form-control` | 78 | missing | by hand |
| submit | form `.vc-form` | 91 | missing | by hand |
| change | checkbox | 93 | missing | by hand |
| change | input `.form-control` | 102 | missing | by hand |
| change | checkbox | 120 | missing | by hand |
| change | checkbox | 136 | missing | by hand |
| change | input “{{xp}} for {{what}}” | 143 | missing | by hand |
| change | input `.form-control` | 160 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Guild Settings → Levels (Manage Guild): on or off, names, XP per level, the member list's badge, and what earns XP and how much. | missing | line 12 |
| Names and amounts as they'd read once saved (the draft's, where it makes sense). | missing | line 36 |

### `components/guild/MediaServerSettings.jsx`

**missing** · 156 lines · Guild Settings → Watch Together (Manage Guild): the guild's Jellyfin or Emby server (server/mediaServers.js).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `services/guildService.js`

Verify: `node e2e/mediaservers.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Change” | 88 | missing | mediaservers.mjs |
| click | button “Disconnect” | 94 | missing | mediaservers.mjs |
| submit | form `.vc-form` | 102 | missing | by hand |
| change | select `.form-select` | 104 | missing | by hand |
| change | url “https://media.example.com” | 108 | missing | by hand |
| change | input `.form-control` | 120 | missing | by hand |
| change | password `.form-control` | 129 | missing | by hand |
| click | button “Cancel” | 144 | missing | by hand |

### `services/historyImport/archive.js`

**missing** · 38 lines · An exported archive as the history import reads it (docs/guilds.md, History imports): its files by path, each read only when needed, so an export of several GB (its media folder) is never in memory at once.

Needs: `utils/zip.js`

Verify: `npx vitest run src/services/historyImport/archive.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| archives > normalises and resolves paths as the export writes them | missing | unit |
| archives > reads picked files and a folder by their paths | missing | unit |
| archives > reads a zip, stored and deflated entries, one at a time | missing | unit |
| archives > refuses what isn't a zip | missing | unit |

### `services/historyImport/discordChatExporter.js`

**missing** · 277 lines · DiscordChatExporter's JSON (one file per channel, the usual archiver output) made into the history import's own shape (docs/guilds.md, History imports), so other archive formats can be added as other adapters.

Needs: `services/historyImport/archive.js`

Verify: `npx vitest run src/services/historyImport/discordChatExporter.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| DiscordChatExporter exports > recognises one | missing | unit |
| DiscordChatExporter exports > reads the channel and its messages oldest first, leaving out system messages | missing | unit |
| DiscordChatExporter exports > makes mentions and custom emoji tokens the server maps, longest names first | missing | unit |
| DiscordChatExporter exports > keeps media files by their path, and links elsewhere as not included; drops link previews | missing | unit |
| DiscordChatExporter exports > keeps replies, commands (with who ran them), bots' rich embeds and forwards | missing | unit |
| DiscordChatExporter exports > writes a poll's question into its empty message, and its result as text | missing | unit |
| DiscordChatExporter exports > lists the custom emoji used in messages and reactions, with their pictures | missing | unit |
| DiscordChatExporter exports > downloads only from the archive's CDN, and not attachments whose links have expired | missing | unit |
| DiscordChatExporter exports > notes threads | missing | unit |
| Where the archive's files, pictures and emoji are, when they're links: the only addresses the importer's browser is asked to download from (an archive is someone else's file). | missing | line 29 |
| A link the browser can download now -> the URL, else null. | missing | line 33 |
| Where a file is: in the export's media folder ('mediaPath'), or a link the browser may download ('remoteUrl'; 'expired' when it no longer works). | missing | line 110 |

### `services/historyImport/runImport.js`

**missing** · 255 lines · The history import as the browser runs it (docs/guilds.md, History imports): read the archive, start the import with its authors and channels, map them, then send each channel's messages oldest first in batches, uploading their files just before.

Needs: `services/historyImport/importService.js`, `services/historyImport/archive.js`, `services/historyImport/discordChatExporter.js`

Verify: no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`; on screen through `node e2e/history-import.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| Files bigger than the server takes (its LIMITS.file) stay "not included". | missing | line 18 |
| A file of the archive ('path' in it, or 'url' to download when 'download'), as a Blob, or null when it isn't there, can't be had or is bigger than 'max' bytes. | missing | line 24 |
| An archive emoji's picture as a File the guild's emoji route takes (typed: a zip's entries have no type). | missing | line 41 |
| Reads picked files (JSON exports, a folder with them and their media, or a zip of that). -> { archive, source, guildName, channels: [{ sourceId, name, category, thread, messages,… | missing | line 52 |
| The same channel exported in parts: put together, without repeats. | missing | line 100 |
| A picture's size, for its attachment (so the message keeps its place while it loads). | missing | line 149 |
| Authors' pictures first (once each; not again on a resumed import). | missing | line 187 |

### `components/guild/GuildImport.jsx`

**missing** · 633 lines · Guild Settings → Import (the owner or Administrator, while Settings → Admin allows it): old chat history from an exported archive into this guild's channels (docs/guilds.md, History imports).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `services/guildService.js`, `components/guild/ConfirmDialog.jsx`, `services/historyImport/importService.js`, `services/historyImport/runImport.js`, `components/ImportedMessage.jsx`

Verify: `node e2e/history-import.mjs`; no test of its own; through `src/components/guild/GuildSettingsDialog.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Import history” | 89 | missing | history-import.mjs |
| click | button “Continue” | 116 | missing | by hand |
| click | button “Edit authors” | 120 | missing | by hand |
| click | button “Delete” | 123 | missing | by hand |
| change | file | 185 | missing | by hand |
| change | file | 189 | missing | by hand |
| change | checkbox `.form-check-input` | 214 | missing | by hand |
| click | button “Cancel” | 227 | missing | by hand |
| click | button “Continue / Next” | 228 | missing | history-import.mjs |
| change | select “What :{{name}}: becomes” | 303 | missing | by hand |
| click | button “Add all the others to this guild” | 318 | missing | history-import.mjs |
| change | select `.form-select` | 331 | missing | by hand |
| change | select “Where #{{name}} goes” | 441 | missing | by hand |
| change | input “Imported” | 492 | missing | history-import.mjs |
| click | button “Cancel” | 508 | missing | by hand |
| click | button “Import {{count}} messages” | 509 | missing | by hand |
| click | button “Stop” | 560 | missing | by hand |
| click | button “Done” | 561 | missing | history-import.mjs |
| change | input “Imported” | 597 | missing | history-import.mjs |
| change | input “Author's name” | 604 | missing | by hand |
| click | button “Cancel” | 625 | missing | by hand |
| click | button “Save” | 626 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Whether an archive emoji's picture can be had (in the archive, or downloaded when allowed). | missing | line 254 |
| An archive emoji's picture: from the archive (an object URL, let go when it's not shown), or its link while downloading is allowed (that site then sees this browser, as the… | missing | line 257 |
| An emoji of the same name if the guild has one, else its name as text. | missing | line 349 |
| Emoji to add from the archive's pictures, the same way (EmojiSettings' route). | missing | line 374 |
| New channels first (the usual way, so the usual checks), in a category of the archive's category's name if the guild has one. | missing | line 397 |

### `components/guild/GuildSettingsDialog.jsx`

**partial** · 466 lines · Deleting the guild: the owner's alone, typing its name to confirm.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/guild/GuildIcon.jsx`, `components/guild/Modal.jsx`, `services/guildService.js`, `utils/permissions.js`, `components/ImageCropper.jsx`, `components/guild/RolesSettings.jsx`, `components/guild/EmojiSettings.jsx` and 4 more

Native: `app/src/guild_settings.rs`, `app/src/guild_settings`, `client/src/guilds/settings.rs`. `node native/compare/guild-settings.mjs`. Its other pages come with the next pieces of Guild Settings, Import with importing history (E3).

Verify: `npx vitest run src/components/guild/GuildSettingsDialog.test.jsx`; `node e2e/guildsettings.mjs`, `node e2e/guilds.mjs`, `node e2e/vanity.mjs`, `node e2e/emojicopy.mjs` (and 20 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Change icon” | 68 | done | by hand |
| change | file | 72 | done | by hand |
| submit | form `.vc-form` | 73 | done | by hand |
| change | input `.form-control` | 76 | done | by hand |
| click | button “Remove icon” | 80 | done | by hand |
| change | input “Guild name to confirm” | 126 | done | unit |
| click | button “Delete guild” | 127 | done | unit |
| change | select “Join log channel” | 167 | done | by hand |
| change | checkbox | 180 | done | by hand |
| submit | form `.vc-form` | 244 | done | by hand |
| change | input “your-guild” | 253 | done | by hand |
| click | button “Copied / Copy” | 273 | done | vanity.mjs |
| click | button “Remove” | 275 | done | vanity.mjs |
| click | button “Revoke” | 321 | done | by hand |
| click | button “Unban” | 357 | done | by hand |
| click | button `.settings-nav-item` | 432 | done | guildsettings.mjs |
| click | button “Back” | 446 | n/a (phone) | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| GuildSettingsDialog > lists every page, grouped, for the owner | partial (Overview, Roles, Invites, Bans and Delete guild) | unit |
| GuildSettingsDialog > opens a page from the list and marks it current | done | unit |
| GuildSettingsDialog > keeps Delete guild for the owner, on its own page | done | unit |
| GuildSettingsDialog > hides groups with nothing left and starts on the first page there is | done | unit |
| GuildSettingsDialog > leaves Import out when the server turns imports off | missing | unit |
| GuildSettingsDialog > says so when there is nothing you may change | done | unit |
| The join log (server/joinLog.js): a text channel where "X joined the guild." appears, and leaves too if chosen. | done | line 136 |
| Shown at once, until the guild's new layout (or a failure) brings back what's saved. | done | line 140 |
| The guild's vanity invite: a permanent link with any number of uses, which only the owner sets (others who manage the guild see it). | done | line 198 |
| Guild settings: a grouped list down the left of the pages you have permission for (Overview, Invites, Levels and Watch Together: Manage Guild; Roles: Manage Roles; Emoji and… | partial (the pages that are there) | line 377 |
| Below a line, without a heading: the rare and the irreversible, last. | partial (Import comes with importing history) | line 405 |
| Phones only: a page showing over the list (computers always show both). | n/a (phone) | line 413 |

### `components/Sidebar.jsx`

**partial** · 299 lines · Loaded when first opened, not with the app (Memory and start-up in docs/desktop-and-site.md).

Needs: `contexts.js`, `utils/mobilePanes.js`, `utils/lastChat.js`, `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `components/guild/GuildIcon.jsx`, `components/Avatar.jsx`, `components/group/GroupPicture.jsx`, `services/guildService.js`, `components/guild/AddGuildDialog.jsx`, `utils/permissions.js` and 12 more

Native: `app/src/rail.rs`, `app/src/rail`. `node native/compare/rail.mjs`, `compare/guilds.mjs`, `compare/menu.mjs`. The green speaker comes with voice channels.

Verify: `npx vitest run src/components/Sidebar.test.jsx`; `node e2e/dmrail.mjs`, `node e2e/guildfolders.mjs`, `node e2e/birdbutton.mjs`, `node e2e/christmas.mjs` (and 21 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.nav-icon` | 178 | done | birdbutton.mjs |
| click | button “Add a guild” | 252 | done | railvoice.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| the rail\'s DM button > is the bird while nothing is unread | done | unit |
| the rail\'s DM button > keeps the bird, with each chat with unread messages under it (its sender, its count), opening that chat | done | unit |
| the rail\'s DM button > shows a group's members' pictures, not its sender's, when it has no picture of its own | done | unit |
| the rail\'s DM button > faces left in encrypted chats and Friends, and turns round everywhere else | done | unit |
| the rail\'s DM button > turns round as you go between a guild and DMs | done | unit |
| the rail\'s DM button > pops on every click, and goes nowhere once on the DM side | done | unit |
| clicking where you already are > stays in the open DM instead of going to bare /dm and back | done | unit |
| clicking where you already are > stays in the open guild's channel, and still opens another guild | done | unit |
| the guild rail voice speaker > is grey where others are in voice, green where you are, and none elsewhere | partial (green once voice channels can be joined) | unit |
| the guild rail voice speaker > is green as soon as this device joins, and moves above a mention badge | partial (green once voice channels can be joined) | unit |
| the guild rail menu > offers the owner's guild options (no Leave), and a member's (no settings) | done | unit |
| the guild rail menu > marks a guild read and sets its notification level | done | unit |
| the guild rail menu > mutes a guild for a while, and unmutes a muted one | done | unit |
| the guild rail menu > leaves a guild after asking, and loads a layout not opened yet | done | unit |
| guild folders > shows a closed folder as its guilds together, and opens it on a click (remembered here) | done | unit |
| guild folders > marks a folder read, renames and recolours it, and ungroups it | done | unit |
| The guild rail down the left (like Discord's): the bird (DMs), then each guild (a pill on the left marks unread messages, a taller one the open guild), then "+" to create or join… | done | line 33 |
| A folder that's gone (ungrouped on another device) closes its menu and dialog. | done | line 78 |
| Helper to check if path is active (starts with) | done | line 83 |
| Clicking the DMs or the guild you're already in does nothing (as in Discord): following the link would open bare /dm or /guild/:id, which shows an empty page for a moment before… | done | line 85 |
| The bird logo is the DM button. It faces left in the encrypted chats (DMs, group DMs, notes) and Friends, and turns round to face right everywhere else, bot DMs included (they… | done | line 92 |

### `hooks/useChannelDrag.js`

**done** · 182 lines · Dragging channels and categories into a new order in the channel list (GuildSidebar), like Discord: a channel can go anywhere, into another category or above them all; a category moves with its channels.

Needs: `hooks/usePointerDrag.js`

Native: `app/src/channels/dragging.rs`, `client/src/guilds/moving.rs`. `node native/compare/channel-drag.mjs <folder> all`.

Verify: `npx vitest run src/hooks/useChannelDrag.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| channelDropTarget > goes before the first row whose middle is below the pointer | done | unit |
| channelDropTarget > puts it at the end of the section above a category's header | done | unit |
| channelDropTarget > puts it in the last section below everything, even an empty category | done | unit |
| categoryDropTarget > goes before the first category whose header's middle is below the pointer, else last | done | unit |
| applying moves > moves a channel before another, to the end of a category, or out of them | done | unit |
| applying moves > moves categories | done | unit |
| Where a dragged channel lands for pointer height 'y', given the other rows in order ([{ kind: 'channel' \| 'category', id, categoryId, top, bottom }]): before the first row whose… | done | line 24 |
| Where a dragged category lands: before the first other category whose header's middle is below the pointer, else last. | done | line 41 |
| The guild's layout with a channel moved (as the server does it): into 'categoryId', before 'beforeId', or at the end of that category. | done | line 52 |
| The drop target for the pointer at 'y' while dragging 'item' ({ kind, id }). | done | line 96 |

### `components/guild/ChannelPermissions.jsx`

**done** · 214 lines · Editing a channel or a category ('category' instead of 'channel') → Permissions (Manage Roles): "Private channel" (hides it from @everyone), then per-role and per-member overrides, each permission denied (✕), inherited (/) or allowed (✓), like Discord.

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/permissions.js`

Native: `app/src/channel_dialogs/overrides.rs`, `client/src/guilds/overrides.rs`. `node native/compare/channel-permissions.mjs <folder> all`.

Verify: `npx vitest run src/components/guild/CategoryPermissions.test.jsx`; `node e2e/roles.mjs`, `node e2e/categorypermissions.mjs`, `node e2e/lists.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Sync now” | 119 | done | unit |
| change | checkbox | 125 | done | by hand |
| click | button `.override-target` | 146 | done | by hand |
| change | select “Add a role or member” | 158 | done | roles.mjs |
| click | button `.override-state` | 187 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ChannelPermissions for a category > shows every type of permission, saves to the category and says how many channels followed | done | unit |
| a channel in a category > says when it is synced | done | unit |
| a channel in a category > offers Sync now when it is not, and is synced after | done | unit |
| a channel in a category > has no strip outside every category | done | unit |
| CategoryDialog > makes a private category for the roles picked | done | unit |
| CategoryDialog > edits a category with Overview and Permissions tabs | done | unit |
| An override with nothing set yet: listed once something is changed. | done | line 164 |

### `components/guild/ChannelWebhooks.jsx`

**done** · 233 lines · The server shrinks the picture (like a profile picture), so the original can be big.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `components/ImageCropper.jsx`, `utils/webhookUrl.js`, `utils/pictureData.js`

Native: `app/src/channel_dialogs/webhooks.rs`, `client/src/guilds/webhooks.rs`. `node native/compare/webhooks.mjs <folder> all`.

Verify: `npx vitest run src/components/guild/ChannelWebhooks.test.jsx`; `node e2e/webhooks.mjs`, `node e2e/webviewposter.mjs`, `node e2e/avatarcrop.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Created {{date}} by {{name}} / Created {{date}}” | 98 | done | by hand |
| click | button “Change picture” | 113 | done | by hand |
| change | file “Webhook picture” | 117 | done | unit |
| change, keydown | input “Webhook name” | 127 | done | unit |
| click | button “Undo picture change / Remove picture” | 138 | done | by hand |
| click | button “Copied! / Copy Webhook URL” | 144 | done | unit |
| click | button “Cancel” | 150 | done | by hand |
| click | button “Delete” | 151 | done | unit |
| click | button “Delete Webhook” | 161 | done | unit |
| click | button “Save Changes” | 164 | done | unit |
| click | button “New Webhook” | 209 | done | unit |
| key | `Enter` |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| ChannelWebhooks > lists the channel's webhooks and makes a new one, opened | done | unit |
| ChannelWebhooks > copies its URL, renames it and deletes it (after asking) | done | unit |
| ChannelWebhooks > crops a picked picture like a profile picture, previews it, and sends the crop on save | done | unit |
| A picture picked and cropped but not saved ({ data, crop, preview }: croppedPictureData's data URI and crop, and a blob URL showing the crop), or null to remove it. | done | line 21 |
| can't draw it here: the whole picture stands in | n/a (browser) | line 66 |

### `components/guild/PrivateChoice.jsx`

**done** · 36 lines · "Private channel" / "Private category" when making one (Manage Roles): the switch, and with it on, the roles (below yours, 'roles') that may see it.

Needs: `i18n/index.js`, `utils/permissions.js`

Native: `app/src/channel_dialogs/private.rs`. `node native/compare/channel-dialogs.mjs <folder> all`.

Verify: `node e2e/roles.mjs`, `node e2e/categorypermissions.mjs`; no test of its own; through `src/components/guild/GuildSidebar.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 11 | done | by hand |
| change | checkbox | 22 | done | by hand |

### `components/guild/ChannelDialog.jsx`

**done** · 239 lines · Creating a channel (no 'channel'; in 'categoryId' if given), optionally private to some roles, or editing one: Overview (name, topic, category, NSFW, a voice channel's bitrate, user limit and region (VoiceChannelSettings), delete), with Manage Roles Permissions (ChannelPermissions) and, for a text channel with Manage Webhooks, Webhooks (ChannelWebhooks).

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`, `utils/permissions.js`, `components/guild/ChannelPermissions.jsx`, `components/guild/ChannelWebhooks.jsx`, `components/guild/VoiceChannelSettings.jsx`, `components/guild/PrivateChoice.jsx`

Native: `app/src/channel_dialogs.rs`, `client/src/guilds/making.rs`. `node native/compare/channel-dialogs.mjs <folder> all`. Its permissions: `node native/compare/channel-permissions.mjs <folder> all`. Its webhooks: `node native/compare/webhooks.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Done” | 92 | done | by hand |
| click | button “Delete channel” | 96 | done | by hand |
| click | button “Cancel” | 109 | done | by hand |
| click | button “Delete” | 110 | done | by hand |
| click | button “Cancel” | 116 | done | by hand |
| click | button `.settings-tab` | 128 | done | by hand |
| submit | form `.vc-form` | 144 | done | by hand |
| change | radio | 149 | done | by hand |
| change | radio | 153 | done | by hand |
| change | radio | 157 | done | by hand |
| change | radio | 161 | done | by hand |
| change | input “new-channel” | 168 | done | by hand |
| change | input “Let everyone know how to use this channel” | 182 | done | by hand |
| change | select `.form-select` | 194 | done | by hand |
| change | checkbox | 206 | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| With only Manage Webhooks, a channel's settings are just its webhooks. | done | line 23 |
| A voice channel's settings, only those changed. | done | line 63 |

### `components/guild/CategoryDialog.jsx`

**done** · 119 lines · Creating a category (no 'category'; with Manage Roles optionally private to some roles) or editing one: Overview (rename, delete: its channels stay, out of it) and, with Manage Roles, Permissions (ChannelPermissions with 'category': its overrides, copied into its synced channels; docs/guilds.md, Category permissions).

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`, `utils/permissions.js`, `components/guild/ChannelPermissions.jsx`, `components/guild/PrivateChoice.jsx`

Native: `app/src/channel_dialogs.rs`, `client/src/guilds/making.rs`. `node native/compare/channel-dialogs.mjs <folder> all`. Its permissions: `node native/compare/channel-permissions.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Done” | 57 | done | by hand |
| click | button “Delete category” | 61 | done | by hand |
| click | button “Cancel” | 65 | done | by hand |
| click | button `.settings-tab` | 75 | done | by hand |
| submit | form `.vc-form` | 90 | done | by hand |
| change | input “New category” | 92 | done | by hand |

### `components/guild/NotificationDialog.jsx`

**done** · 54 lines · Your notification level for the guild (all messages, only mentions, nothing): which of its messages push to your devices.

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`

Native: `app/src/guild_dialogs.rs`. `node native/compare/channels.mjs`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Done” | 35 | done | by hand |
| change | radio | 41 | done | by hand |

### `components/guild/ChannelMenu.jsx`

**done** · 133 lines · A channel's menu in the channel list (right-click, or touch and hold on a phone), like Discord's: Mark As Read, Mute Channel (for how long) or Unmute, its Notification Settings (your own level for it, or the guild's), Copy Link, Copy Channel ID; with Manage Channels also Edit, Duplicate (a copy with the same permissions: 'onClone') and Delete.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/copyId.js`, `utils/channelMutes.js`, `utils/permissions.js`, `components/ContextMenu.jsx`, `components/guild/ChannelIcon.jsx`

Native: `app/src/guild_menus.rs`. `node native/compare/channels.mjs`, `node native/compare/channel-dialogs.mjs <folder> all`. Edit for those who may only change its webhooks: `node native/compare/webhooks.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Mark As Read” |  | done | by hand |
| menu item | “Unmute Channel” |  | done | by hand |
| menu item | “Mute Channel” |  | done | by hand |
| menu item | “Notification Settings” |  | done | by hand |
| menu item | “Use Guild Default” |  | done | by hand |
| menu item | “Copy Link” |  | done | by hand |
| menu item | “Edit Channel” |  | done | by hand |
| menu item | “Duplicate Channel” |  | done | by hand |
| menu item | “Delete Channel” |  | done | by hand |

### `components/guild/CategoryMenu.jsx`

**done** · 90 lines · A category's menu in the channel list (right-click, or touch and hold on a phone): Mark As Read (every channel in it you can see), Mute Category (for how long: every channel in it and their threads, as muting each would) / Unmute Category, Collapse / Expand, Copy Category ID (the bot API's); with Manage Channels also Edit, Create Channel (in it) and Delete (its channels stay, uncategorised).

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `services/guildService.js`, `utils/copyId.js`, `utils/channelMutes.js`, `utils/permissions.js`, `components/ContextMenu.jsx`

Native: `app/src/guild_menus.rs`. `node native/compare/channels.mjs`, `node native/compare/channel-dialogs.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| menu item | “Mark As Read” |  | done | by hand |
| menu item | “Unmute Category” |  | done | by hand |
| menu item | “Mute Category” |  | done | by hand |
| menu item | “Expand Category / Collapse Category” |  | done | by hand |
| menu item | “Edit Category” |  | done | by hand |
| menu item | “Create Channel” |  | done | by hand |
| menu item | “Delete Category” |  | done | by hand |

### `components/guild/CloneChannelDialog.jsx`

**done** · 60 lines · Duplicate Channel (from the channel menu, like Discord's Clone Channel): a new channel just below this one with the same type, topic, category and permissions, named as typed (the same name to start with).

Needs: `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`

Native: `app/src/channel_dialogs.rs`. `node native/compare/channel-dialogs.mjs <folder> all`.

Verify: no test of its own; through `src/components/guild/GuildSidebar.test.jsx`; on screen through `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 37 | done | by hand |
| submit | form | 44 | done | by hand |
| change | input `.form-control` | 46 | done | by hand |

### `components/guild/GuildSidebar.jsx`

**partial** · 699 lines · Loaded when first opened, not with the app (Memory and start-up in docs/desktop-and-site.md).

Needs: `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `services/voiceService.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/permissions.js`, `utils/levels.js`, `hooks/useBackCloses.js`, `components/ContextMenu.jsx` and 28 more

Native: `app/src/channels.rs`, `app/src/guild_menus.rs`. `node native/compare/channels.mjs`, `node native/compare/channel-dialogs.mjs <folder> all`. Dragging: `node native/compare/channel-drag.mjs <folder> all`. Joining and moving in voice: `compare/voice-channel.mjs`, `compare/voice-move.mjs`. Guild Settings and events come with their own pieces (E3, E4). A thread's row opens its address; the thread itself comes with threads.

Verify: `npx vitest run src/components/guild/GuildSidebar.test.jsx`; `node e2e/voicemove.mjs`, `node e2e/guilds.mjs`, `node e2e/categorymute.mjs`, `node e2e/categorypermissions.mjs` (and 84 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Edit {{name}}” | 341 | done | by hand |
| click | button “Live: {{name}}” | 364 | missing | by hand |
| click | button `.guild-header-button` | 389 | done | voicemove.mjs |
| click | button “Invite People” | 403 | done | unit |
| click | button “Guild Settings” | 408 | missing | unit |
| click | button “Leaderboard” | 413 | missing | levels.mjs |
| click | button “Audit Log” | 418 | missing | voicemove.mjs |
| click | button “Create Event” | 423 | missing | unit |
| click | button “Create Channel” | 429 | done | unit |
| click | button “Create Category” | 432 | done | unit |
| click | button “Notification Settings” | 437 | done | unit |
| click | button “Leave Guild” | 443 | done | unit |
| contextmenu, touchstart | nav “Channels” | 452 | done | unit |
| click | button “Calendar” | 475 | missing | unit |
| click | button “Happening now: {{name}}” | 485 | missing | by hand |
| click | button `.guild-category-toggle` | 519 | done | guilds.mjs |
| click | button “Edit category {{name}}” | 533 | done | by hand |
| click | button “Create channel in {{name}}” | 542 | done | by hand |
| menu item | “Create Channel” |  | done | unit |
| menu item | “Create Category” |  | done | unit |
| menu item | “Invite People” |  | done | unit |
| listens | `mousedown` on document |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| moving people between voice channels > lets an administrator drag someone onto another voice channel | done | unit |
| moving people between voice channels > isn't offered to members who aren't administrators, or on a phone | done | unit |
| moving people between voice channels > lists the threads you joined under their channel, opening in full view | missing | unit |
| moving people between voice channels > lists channels under their categories, marking the open one | done | unit |
| moving people between voice channels > marks unread channels, except the open one | done | unit |
| moving people between voice channels > shows unread mentions of you as a red count, except on the open channel | done | unit |
| moving people between voice channels > dims a muted channel and doesn't mark it unread, but still counts mentions of you | done | unit |
| moving people between voice channels > dims the channels of a muted category, the bell on the category only | done | unit |
| moving people between voice channels > right-clicking a channel opens its menu: a member's | done | unit |
| moving people between voice channels > an owner's channel menu also edits, duplicates and deletes; a voice channel's mutes its chat | missing | unit |
| moving people between voice channels > marks a channel read from its menu | done | unit |
| moving people between voice channels > mutes a channel from its menu, for as long as picked | done | unit |
| moving people between voice channels > sets a channel's own notification level, or back to the guild's | done | unit |
| moving people between voice channels > copies a link to the channel | done | unit |
| moving people between voice channels > copies a channel's id, and a category's as bots see it | done | unit |
| moving people between voice channels > duplicates and deletes a channel from its menu | missing | unit |
| moving people between voice channels > a category's menu collapses it and, for managers, edits and deletes it | missing | unit |
| moving people between voice channels > mutes a category from its menu, for as long as picked, and unmutes it | done | unit |
| moving people between voice channels > right-clicking the list's empty space offers creating and inviting, as allowed | missing | unit |
| moving people between voice channels > a member's empty-space menu only invites; right-clicking a channel still opens the channel's | done | unit |
| moving people between voice channels > on a phone: no edit buttons, and touch and hold opens the menu as a sheet | n/a (phone) | unit |
| moving people between voice channels > offers to unmute a muted channel, saying until when | done | unit |
| moving people between voice channels > collapses a category but keeps unread channels showing, and remembers it | done | unit |
| moving people between voice channels > gives the owner management items and edit buttons | missing | unit |
| moving people between voice channels > lets a member invite and leave, but not manage | done | unit |
| moving people between voice channels > offers what your permissions allow | missing | unit |
| moving people between voice channels > shows a lock on private channels | done | unit |
| moving people between voice channels > opens the invite dialog with a fresh link | missing | unit |
| moving people between voice channels > lists who's in a voice channel under it, with mute and deafen | done | unit |
| moving people between voice channels > rings whoever is talking in your own voice channel | missing | unit |
| moving people between voice channels > joins a voice channel on click (desktop) but only opens it on a phone | missing | unit |
| moving people between voice channels > opens a thread over its channel on a phone (no full view there) | n/a (phone) | unit |
| moving people between voice channels > doesn't join from a phone | n/a (phone) | unit |
| events > shows how many there are and which voice channel has one on, and lists them | missing | unit |
| events > opens the event a link names | missing | unit |
| events > offers Create Event to those with Create Events | missing | unit |
| The guild's column next to the guild rail (like Discord): its name, with a menu (invite, settings, audit log, create channel/category, leave), then its channels, grouped in… | missing | line 82 |
| Touch and hold on the list's empty space (not a row) opens its menu on a phone. | n/a (phone) | line 142 |
| An event link opens the event, a repeating one's on its date (&on=) if it has one (and the link's ?event= goes, so closing it stays closed). | missing | line 153 |
| The menu closes with Back on a phone, and on any click outside it. | done | line 168 |
| A muted channel isn't unread (its mentions still count). | done | line 189 |
| The row whose menu is open (gone if it was deleted meanwhile). | done | line 198 |
| Events on now, soonest started first: listed under Calendar (and a voice one under its channel). | missing | line 210 |
| Storage unavailable: it just won't be remembered. | done | line 224 |
| A voice channel joins on click (desktop). | missing | line 242 |
| A joined thread, indented under its channel; on a computer it opens in full view, as in Discord (on a phone a thread always covers its channel). | missing | line 251 |
| A voice channel's messages are only seen while its chat is open. | done | line 279 |
| Muted itself or with its category (only its own mute gets the bell; the category has one). | done | line 284 |
| Opens the chat without joining (clicking the channel joins). | missing | line 328 |
| Right-click on the empty space (a row's own menu has already handled its clicks). | done | line 456 |
| Collapsed, a category still shows the open channel, unread ones and your voice channel (like Discord). | partial (your own voice channel comes with voice channels) | line 504 |
| Back to the date edited ("this event"), or the event (a new one after "this and following"). | missing | line 631 |

### `hooks/useGuildList.js`

**partial** · 502 lines · The logged-in user's guilds, for the whole layout (Layout puts this in LayoutContext): - 'guilds': the list for the guild rail ([{ id, name, owner, icon\_version }]). - 'layouts': guilds opened so far, by id, with their 'categories' and 'channels' (a voice channel's 'voice': who's in it) ('loadGuild(id)' fetches one; websocket updates keep them current). - 'guildVoice': { [guildId]: 'self' \| 'others' } for guilds…

Needs: `utils/voiceStreams.js`, `utils/ws-client.js`, `services/guildService.js`, `utils/permissions.js`, `utils/guildFolders.js`

Native: `client/src/guilds`, `app/src/home/guilds.rs`. `cargo test -p voicaw-client guilds::`, `node native/compare/guilds.mjs`.

Verify: `npx vitest run src/hooks/useGuildList.test.js`

| Behaviour or edge case | Status | From |
|---|---|---|
| useGuildList guildVoice > follows who is in voice in every guild, and whether it is you | partial | unit |
| useGuildList reconnecting > fetches the opened guilds' layouts again, so voice leaves missed while offline go | partial | unit |
| useGuildList emojis > loads a guild's emoji when you join it | partial | unit |
| useGuildList guild mutes > drops a channel read on another device, mentions and all, and recounts a partly read one | partial | unit |
| useGuildList guild mutes > leaves a muted guild's unread messages out, but not its mentions, until unmuted or run out | partial | unit |
| useGuildList category mutes > leaves a muted category's channels and threads out, but not their mentions, until unmuted or run out | partial | unit |
| useGuildList folders > builds the rail from the folders, saves a new one and follows other devices | done | unit |
| The rail waits for the folders the first time, so its guilds don't jump into them. | done | line 64 |
| A live message in a channel whose category isn't known yet (its guild not opened, no unread row from the server), in a guild with a muted category: the unread list is fetched… | partial | line 100 |
| Mutes changed on another device, voice joins and leaves, and emoji added or removed, while this one was offline are caught up on. | partial | line 244 |
| Each channel's category ({ [channelId]: categoryId }; a thread: its channel's), from the layouts opened so far and the unread rows (which carry it for guilds not opened yet). | partial | line 279 |
| Puts the guilds in 'guildIds' order (any not listed keep their place at the end). | done | line 333 |
| not opened yet: its layout will have it | partial | line 399 |
| A channel read on one of your devices: its unread row (and mentions) goes, or (read up to an older message) the counts are fetched again. | partial | line 435 |
| Sent to you, right after the message itself, when it mentions you. | done | line 441 |
| Archived threads leave the list (the channel's thread list still has them). | partial | line 455 |

### `components/guild/MemberList.jsx`

**partial** · 115 lines · The guild's members down the right (like Discord), names in their role colour.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `utils/permissions.js`, `utils/levels.js`, `hooks/useLongPress.js`, `utils/personMenu.js`, `hooks/usePresence.js`, `components/StatusIcon.jsx` and 5 more

Native: `app/src/members.rs`, `client/src/guilds/people.rs`: the list. `node native/compare/members.mjs`. The card comes next.

Verify: `npx vitest run src/components/guild/MemberList.test.jsx`; `node e2e/guilds.mjs`, `node e2e/levels.mjs`, `node e2e/memberswipe.mjs`, `node e2e/presence.mjs` (and 11 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.member-row` | 60 | missing | guilds.mjs |
| click | button “Close members” | 94 | n/a (phone) | guilds.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| MemberList > groups and colours members | done | unit |
| MemberList > lets you give roles below yours to people below you | missing | unit |
| MemberList > searches the roles to add: focused when + opens it, Enter adds the first match, Escape closes | missing | unit |
| MemberList > opens the card over the chat, not inside the list, and closes it on Escape or a click elsewhere | missing | unit |
| MemberList > doesn't offer anything over people as high or higher | missing | unit |
| MemberList > tags bots and leaves a bot's own role alone | partial | unit |
| MemberList > offers the channel's bots' user commands as Apps on the card | done | unit |
| MemberList > shows no buttons without the permissions (Message, Kick, Block... are in the right-click menu) | missing | unit |
| levels > shows levels beside pictures, not level 0, in the guild's words | done | unit |
| levels > hides them when the guild turns them off, or off the member list | done | unit |
| levels > shows the level, rank and progress on the card, and lets Manage Levels change it | missing | unit |
| levels > never mentions XP when one XP is one level | missing | unit |
| Phone: holding a row opens the person's menu as a sheet (the tap that ends it isn't a click). | n/a (phone) | line 48 |

### `components/guild/VoiceChatPane.jsx`

**done** · 57 lines · A voice channel's chat beside it, like Discord's: the channel's own messages (GuildView's 'conversation'), for anyone who can see the channel, in the call or not.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `utils/permissions.js`, `components/ChatPane.jsx`

Native: `app/src/channel.rs`, `app/src/side_pane.rs`. `node native/compare/voice-chat.mjs`.

Verify: `node e2e/threads.mjs`, `node e2e/attachpanel.mjs`, `node e2e/focus.mjs`, `node e2e/voicechat.mjs`; no test of its own; through `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back to {{name}}” | 20 | n/a (phone) | by hand |
| click | button “Close chat” | 30 | done | voicechat.mjs |

### `hooks/useChannel.js`

**partial** · 461 lines · Older history is fetched in pages this size as you scroll up.

Needs: `services/floatingVideo.js`, `utils/botComponents.js`, `utils/catchUp.js`, `utils/ws-client.js`, `services/guildService.js`, `services/pollService.js`, `hooks/useCatchUp.js`, `utils/messageOrder.js`

Native: `client/src/chat` (`With::Channel`), `app/src/messages/open.rs`. `node native/compare/channel.mjs`.

Verify: `npx vitest run src/hooks/useChannel.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| useChannel > keeps where the unread messages started, as reading the channel on opening said | done | unit |
| useChannel > doesn't for a document's replies (the channel's unread may be under other documents) | missing | unit |
| useChannel and bots > puts an ephemeral reply in time order, edits it, and drops it on delete or Dismiss | done | unit |
| useChannel and bots > takes new components from a bot's edit | done | unit |
| useChannel and polls with hidden results > follows how many voted, and gets the votes once the server lets them go | done | unit |
| useChannel while loading > shows a message that came before the first page did | missing | unit |
| useChannel while loading > doesn't fetch twice when nothing came, or only in another channel | missing | unit |
| One guild text channel (or, with 'documentId', one document's replies in a document channel): loads and pages its history, sends, edits and deletes, applies live changes from the… | partial | line 30 |
| Bumped by retry() (an error state's Try again): loads it again. | missing | line 41 |
| The channel whose history is loaded (null while loading), so a jump waits for it. | done | line 43 |
| Where the unread messages started when the channel opened ({ id }; useConversation's). | done | line 47 |
| Looking at older history after a jump (jumpTo): there are newer messages than those shown. | done | line 50 |
| The channel (and document) being shown, so late responses for a previous one are ignored. | done | line 61 |
| A poll that hid its votes has closed: gets them. | done | line 77 |
| Load the newest page; the only place history is (re)loaded (older pages are prepended by loadMoreMessages). | done | line 103 |
| Marked read even when empty, so the badge goes. | done | line 128 |
| A new message from the websocket. Our own echo replaces the matching pending message (or is dropped, if the send's response already did). | done | line 167 |
| shown when the list reaches the present again | done | line 170 |
| An ephemeral message goes where its time puts it (it's never in a loaded page). | done | line 186 |
| The websocket echo may already have replaced it (then it has the real id). | done | line 230 |
| Whatever the websocket missed (the phone asleep, a reconnect): the newest page again. | done | line 275 |
| Jumping to a message that isn't loaded (search, pins, a reply far back, a link): the page around it replaces the list, which then loads newer pages as you scroll down ('hasNewer')… | done | line 288 |
| The server doesn't push messages here while this device is looking at the channel. | missing | line 334 |
| Only this chat's: in a document channel, this document's replies. | missing | line 350 |
| Link previews the server made after the message was sent or edited (server/linkPreviews.js), or "Remove previews". | done | line 372 |
| A bot's ephemeral reply, only to you (server/interactions.js): kept here only, in time order, until reload or Dismiss. | done | line 382 |
| Someone voted, or took it back, in a poll that hides its votes: only how many have. | done | line 404 |
| A history import added, changed or removed messages here (server/guildImports.js): loaded again, unless you're looking further back (it applies when you come back). | partial | line 424 |

### `components/guild/GuildSearch.jsx`

**partial** · 54 lines · Searching the guild, server side (routes/guildSearch.js), in MessageSearch's box: words plus from:, mentions:, in: and has:.

Needs: `contexts.js`, `i18n/index.js`, `components/Icon.jsx`, `services/guildService.js`, `utils/preferences.js`, `components/MessageSearch.jsx`, `hooks/useChannel.js`

Native: `app/src/talk/search.rs`, `client/src/chat/in_guild.rs`. `node native/compare/guild-search.mjs`. What NSFW channels have is only counted, until they can be opened (E3).

Verify: `node e2e/search.mjs`; no test of its own; through `src/components/guild/GuildView.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| A result from an NSFW channel has its media covered, as in the channel, and isn't shown at all until you've said you're 18 or over (NsfwAgeGate). | partial | line 17 |

### `components/guild/ChannelMuteMenu.jsx`

**done** · 94 lines · Mute or unmute a channel (your own setting, like Discord's): a menu floating by 'anchor' (a rect: the channel header's bell button; 'align' 'end' lines its right edge up with the anchor's; the channel list's menu, ChannelMenu, has the same choices), kept on screen; closes on a pick, a click elsewhere, Escape or (on a phone) Back.

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/channelMutes.js`, `hooks/useBackCloses.js`

Native: `app/src/guild_menus.rs` (`mute_menu`), `app/src/channel.rs`. `node native/compare/channel.mjs`.

Verify: `node e2e/mutes.mjs`; no test of its own; through `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Unmute Channel” | 67 | done | mutes.mjs |
| click | button `.guild-menu-item` | 77 | done | by hand |
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `keydown` on window |  | done | by hand |

### `components/guild/ThreadDialog.jsx`

**done** · 81 lines · How much of a message a thread's suggested name takes.

Needs: `i18n/index.js`, `utils/attachmentMarkup.js`, `utils/guildDisplay.js`, `components/guild/Modal.jsx`, `services/guildService.js`, `emoji/customEmoji.js`

Native: `app/src/threads/dialog.rs`, `client/src/chat/brief.rs` (the suggested name). `node native/compare/threads.mjs`.

Verify: no test of its own; through `src/components/guild/GuildView.test.jsx`; on screen through `node e2e/threads.mjs`, `node e2e/voicechat.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Cancel” | 51 | done | by hand |
| submit | form `.vc-form` | 58 | done | by hand |
| change | input “New thread” | 67 | done | by hand |

### `components/guild/ThreadPane.jsx`

**done** · 269 lines · A thread beside its text channel ('parent'), like Discord's: its name, a menu (join or leave, rename and archive for its starter or Manage Messages, delete for Manage Messages, copy link), and its chat (ChatPane over useChannel, as the side chat), which starts, above its first message, with the thread's name, who started it and the message it started from (ThreadStart).

Needs: `contexts.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/ws-client.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `services/guildService.js`, `utils/copyId.js`, `utils/permissions.js`, `components/ContextMenu.jsx` and 5 more

Native: `app/src/threads/pane.rs`, `app/src/threads/start.rs`. `node native/compare/threads.mjs`.

Verify: `node e2e/threads.mjs`, `node e2e/history-import.mjs`, `node e2e/avatar.mjs`, `node e2e/profilecards.mjs` (and 65 more scripts that touch it); no test of its own; through `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back to #{{name}}” | 122 | n/a (phone) | by hand |
| click | button “Back to #{{name}}” | 131 | done | by hand |
| click | button “Join” | 139 | done | threads.mjs |
| click | button “Thread options” | 144 | done | by hand |
| click | button “Show beside the channel / Open in full view” | 155 | done | threads.mjs |
| click | button “Close thread” | 166 | done | threads.mjs |
| menu item | “Leave Thread” |  | done | by hand |
| menu item | “Join Thread” |  | done | by hand |
| menu item | “Rename Thread” |  | done | by hand |
| menu item | “Unarchive Thread” |  | done | by hand |
| menu item | “Archive Thread” |  | done | threads.mjs |
| menu item | “Copy Link” |  | done | channel-mentions.mjs |
| menu item | “Delete Thread” |  | done | by hand |

### `components/guild/ThreadList.jsx`

**done** · 127 lines · A text channel's threads, under the header's threads button ('anchor', its rect) on a computer, over the whole screen on a phone: active ones, then archived, most recently active first, kept current by thread events.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/ws-client.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`

Native: `app/src/threads/list.rs`. `node native/compare/threads.mjs`.

Verify: `node e2e/threads.mjs`; no test of its own; through `src/components/guild/GuildView.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.thread-list-item` | 74 | done | by hand |
| click | button “Create” | 93 | done | threads.mjs |
| click | button “Close” | 97 | done | threads.mjs |
| key | `Escape` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (phone) | by hand |
| listens | `keydown` on window |  | done | by hand |

### `components/guild/NsfwAgeGate.jsx`

**missing** · 46 lines · What an NSFW channel (or a thread in one) shows until you've ticked "I am 18 or over": the answer is kept with your account (the 'adultConfirmed' preference, so you're asked once on every device), never a date of birth or an age.

Needs: `i18n/index.js`, `utils/preferences.js`

Verify: `npx vitest run src/components/guild/NsfwAgeGate.test.jsx`; `node e2e/nsfw.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 31 | missing | by hand |
| click | button “Go back” | 37 | missing | unit |
| click | button “Continue” | 38 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| NSFW age gate > opens only once "I am 18 or over" is ticked, saving just that answer | missing | unit |
| NSFW age gate > says so when it could not be saved, and stays closed | missing | unit |
| NSFW age gate > goes back without asking anything | missing | unit |

### `components/guild/GuildView.jsx`

**partial** · 614 lines · Whether a voice channel's chat was last left open (on a computer).

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/ws-client.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `services/guildService.js`, `utils/permissions.js`, `hooks/useBackCloses.js`, `utils/personMenu.js`, `components/guild/ChannelIcon.jsx`, `utils/preferences.js` and 16 more

Native: `app/src/channel.rs`: its header, chat, members and threads. `node native/compare/channel.mjs`, `node native/compare/members.mjs`, `node native/compare/threads.mjs`, `node native/compare/voice-chat.mjs`.

Verify: `npx vitest run src/components/guild/GuildView.test.jsx`; `node e2e/threads.mjs`, `node e2e/voicechat.mjs`, `node e2e/guilds.mjs`, `node e2e/memberswipe.mjs` (and 13 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Hide chat / Show chat” | 401 | missing | unit |
| mousedown, touchstart, click | button “Unmute channel / Mute channel” | 413 | done | mutes.mjs |
| click | button “Pinned messages” | 433 | done | by hand |
| click | button “Threads” | 446 | done | unit |
| click | button “Hide member list / Show member list” | 461 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| GuildView > opens the first text channel when none is given | done | unit |
| GuildView > loads the channel, shows its header, and marks it read | done | unit |
| GuildView > sends plain text, and the websocket echo does not duplicate it | done | unit |
| GuildView > applies live messages, edits, deletes and reactions for this channel only | done | unit |
| GuildView > reacts with plain emoji | done | unit |
| GuildView > follows the channel's permissions: no composer or reactions without them | done | unit |
| GuildView > colours names by their highest coloured role, and follows role changes | done | unit |
| GuildView > shows who's in a voice channel, and joins it | done | unit |
| GuildView > opens a voice channel's chat beside it without joining, and remembers it open | done | unit |
| GuildView > reopens a voice channel with its chat if it was left open | done | unit |
| GuildView > says so when voice isn't set up | missing | unit |
| GuildView > lists and suggests only the people who can see the channel, and tells the server what is open | done | unit |
| GuildView > loads a guild it doesn't have yet, and says so if it can't | done | unit |
| threads > opens ?thread= beside the channel, in place of the member list | done | unit |
| threads > opens a thread in full view (&full=1) without the channel, and back beside it | done | unit |
| threads > lists the channel's threads from the header, and starts one | done | unit |
| A guild page (/guild/:guildId/:channelId): the channel's header (name, topic, members button), its chat (ChatPane over useChannel) and the member list. | partial | line 39 |
| Phones: the member list covers the whole page, closed until asked for; Back (or a swipe to the right, in MemberList) closes it. | n/a (phone) | line 67 |
| A search result to scroll to ({ channelId, messageId }), once its channel is loaded. | done | line 104 |
| An NSFW channel stays closed (NsfwAgeGate: nothing loaded, nothing marked read) until you've said you're 18 or over; until your preferences have loaded, it's only "Loading…". | missing | line 118 |
| A voice channel's chat: loaded (and marked read) only while it's open. | done | line 126 |
| On a phone it's a page of its own: Back closes it. | n/a (phone) | line 130 |
| On a computer, a voice channel opens with its chat if it was left open (however it was opened or closed: the header, the channel list's button, a search result). | done | line 134 |
| Storage unavailable: not remembered. | missing | line 152 |
| Load the guild's layout if this is the first visit (or it just appeared). | done | line 175 |
| A channel that isn't in the layout may have just been created: fetch the layout again. | partial | line 184 |
| Who can see the channel (a Set of user ids; null until known): the member list and "@" suggestions only show them. | done | line 231 |
| A list channel uses the space for its tasks' details instead, a document channel for replies. | missing | line 343 |
| Beside the chat on a computer; on a phone over the whole page, header included. | missing | line 372 |
| A thread opened beside it takes the focus instead. | done | line 546 |

### `components/guild/InvitePage.jsx`

**missing** · 79 lines · /invite/:code: who invited you to which guild, and a button to join (or open it, if you're already in).

Needs: `contexts.js`, `i18n/index.js`, `utils/guildDisplay.js`, `components/guild/GuildIcon.jsx`, `services/guildService.js`

Verify: `node e2e/vanity.mjs`, `node e2e/guilds.mjs`, `node e2e/history-import.mjs`, `node e2e/joinlog.mjs` (and 1 more scripts that touch it); no test of its own; through `src/App.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back to Voicaw” | 51 | missing | by hand |
| click | button “Go to guild” | 65 | missing | by hand |
| click | button “Accept invite” | 69 | missing | vanity.mjs |

## Phase 13: Settings, admin, developer pages

Settings' pages and the developer portal. Needs phases 1, 2, 3, 4, 5, 6, 7, 8, 9, 10.

### `hooks/useDesktopApp.js`

**missing** · 126 lines · The desktop app's side of the logged-in page (from Layout); does nothing in a browser: - notifications: the server sends it what would be a web push; the text is worked out exactly as the service worker does (DM previews decrypted here, on the device), and the app shows it.

Needs: `utils/desktop.js`, `voice/audioSettings.js`, `utils/ws-client.js`, `voice/pushToTalk.js`, `voice/voiceClient.js`, `voice/callClient.js`, `services/pushNotifications.js`

Verify: `npx vitest run src/hooks/useDesktopApp.test.jsx`

| Behaviour or edge case | Status | From |
|---|---|---|
| useDesktopApp > keeps sharing activities across navigations (set up once), and opens links with the latest navigate | missing | unit |
| a reaction not to show (a poll vote) | missing | line 32 |
| (Older copies of the app have no Rich Presence.) | missing | line 55 |
| The notification's picture as a data URL (the app's main process can't fetch it with the page's access); the app's logo if it can't be loaded. | missing | line 104 |

### `hooks/useAndroidApp.js`

**missing** · 94 lines · The Android app's side of the logged-in page (from Layout); does nothing elsewhere: - its push registration (a Firebase token, see services/pushService.js) - opening the chat a notification was for ('navigate') - what another app shared ('share', for components/ShareDialog.jsx) - the call notification's Answer, and the ongoing-call notification's Mute and Hang up - keeping that ongoing-call notification up to date…

Needs: `utils/mobilePanes.js`, `i18n/index.js`, `utils/android.js`, `services/pushService.js`, `voice/voiceClient.js`, `voice/callClient.js`, `services/shareService.js`, `hooks/useVoice.js`, `hooks/useCall.js`, `utils/voiceTitle.js`, `services/keyboardContent.js`

Verify: no test of its own; through `src/components/Layout.test.jsx`; on screen through `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| A new function on every route change: the listeners below stay, so opening a chat doesn't take them down and register the phone again. | missing | line 21 |
| the chat, even if the list was showing | missing | line 37 |
| Shared from another app (Share.java): the share screen (ShareDialog). | missing | line 39 |
| The phone rings from the call's push (the page doesn't, see callClient.js); answered, declined or ended here, it stops at once rather than when the next push arrives. | missing | line 61 |

### `services/developerService.js`

**missing** · 60 lines · Puts applications' bots (and anyone given as 'users') in the profile store, so Avatar and displayName draw them on pages outside the app's layout.

Needs: `utils/profiles.js`, `utils/api.js`, `utils/guildDisplay.js`

Verify: no test of its own; through `src/components/developers/AuthorizePage.test.jsx`, `src/components/developers/DeveloperPortal.test.jsx`; on screen through `node e2e/blockmenu.mjs`, `node e2e/login.mjs`

| Behaviour or edge case | Status | From |
|---|---|---|
| The new application, with its bot's 'token' (shown this once). | missing | line 21 |
| A new token (the old one stops working): { token }. | missing | line 26 |
| Login with Voicaw: a new client secret (the old one stops working): { client\_secret }. | missing | line 29 |

### `components/developers/DeveloperPage.jsx`

**missing** · 37 lines · The developer pages' own frame (the portal and the authorise page are pages of their own, not inside the app's rail and sidebar): a header with the way back and the docs, then the page.

Needs: `i18n/index.js`, `components/Icon.jsx`, `hooks/usePageTitle.js`, `services/developerService.js`

Verify: `node e2e/bots.mjs`, `node e2e/login.mjs`; no test of its own; through `src/components/developers/AuthorizePage.test.jsx`, `src/components/developers/DeveloperPortal.test.jsx`

### `components/developers/PermissionChecklist.jsx`

**missing** · 44 lines · Bot permissions as ticks, in groups. 'selected' is a Set of names; 'only' limits the list to those names (the authorise page shows only what's asked for); 'disabled(p)' greys one out with 'disabledHint'.

Needs: `i18n/index.js`, `utils/botPermissions.js`

Verify: no test of its own; through `src/components/developers/AuthorizePage.test.jsx`; on screen through `node e2e/login.mjs`, `node e2e/avatarcrop.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 28 | missing | by hand |

### `components/developers/AuthorizePage.jsx`

**missing** · 271 lines · The scopes a login link asks for (server/oauth.js); anything else is a bot invite.

Needs: `hooks/useAuth.js`, `i18n/index.js`, `utils/profiles.js`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `services/developerService.js`, `components/developers/DeveloperPage.jsx`, `utils/botPermissions.js`, `components/developers/PermissionChecklist.jsx`

Verify: `npx vitest run src/components/developers/AuthorizePage.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Back to Voicaw” | 114 | missing | by hand |
| click | button “Cancel” | 143 | missing | unit |
| click | button “Authorise” | 144 | missing | unit |
| click | button “Back to Voicaw” | 209 | missing | by hand |
| click | button “Open {{guild}}” | 228 | missing | by hand |
| submit | form | 233 | missing | by hand |
| change | select `.form-select` | 236 | missing | by hand |
| click | button “Cancel” | 259 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| AuthorizePage > shows the bot and what it asks for, and adds it with what's still ticked | missing | unit |
| AuthorizePage > can't give permissions you don't have in the guild chosen | missing | unit |
| AuthorizePage > says so for an unknown or private bot, and for a link without one | missing | unit |
| AuthorizePage for Login with Voicaw > says what the site gets and where you go, and sends you back with the code | missing | unit |
| AuthorizePage for Login with Voicaw > cancelling tells the site | missing | unit |
| AuthorizePage for Login with Voicaw > doesn't ask again with prompt=none once you've let it in | missing | unit |
| AuthorizePage for Login with Voicaw > never leaves for an unknown redirect, but tells the site about its own mistakes | missing | unit |
| AuthorizePage for Login with Voicaw > never follows an address that isn't a website (another server could send one) | missing | unit |
| Sends the page to the site ('location', from the server: one of the application's redirect URIs). | missing | line 19 |
| Login with Voicaw: the application, who made it, what it'll know about you and where you'll go; Authorise sends you back to the site with a code, Cancel with access\_denied. | missing | line 42 |
| A bot's invite link (/oauth2/authorize?client\_id=…&scope=bot&permissions=…): the bot, who made it, a guild you manage to add it to, and the permissions it asks for, which you can… | missing | line 154 |
| A guild\_id in the link is only kept if it's one of yours. | missing | line 176 |

### `components/NotificationSettings.jsx`

**missing** · 109 lines · Settings → Notifications: turn this device's notifications on or off, send a test one, and what to do when the browser blocks them.

Needs: `contexts.js`, `i18n/index.js`, `utils/errors.js`, `utils/desktop.js`, `services/pushService.js`

Verify: `npx vitest run src/components/NotificationSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Turn on” | 84 | missing | unit |
| click | button “Try again” | 89 | missing | unit |
| click | button “Turn off” | 95 | missing | unit |
| click | button “Send test notification” | 98 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| NotificationSettings > turns notifications on | missing | unit |
| NotificationSettings > turns them off for this device and remembers it | missing | unit |
| NotificationSettings > sends a test notification and says how many devices got it | missing | unit |
| NotificationSettings > explains blocked notifications and the iOS Home Screen requirement | missing | unit |
| NotificationSettings > makes sure this device is registered when notifications look on | missing | unit |
| NotificationSettings > shows why this device could not be registered and offers to try again | missing | unit |
| NotificationSettings > distinguishes no devices from devices that could not be reached | missing | unit |
| Browser permission alone doesn't mean this device is registered with the server for this account, so when notifications look "on", make sure (and show it if that fails). | missing | line 28 |
| enableNotifications must be the first thing awaited in the click (iOS gesture rule). | missing | line 59 |

### `components/ReactionNotificationSettings.jsx`

**missing** · 41 lines · Settings → Notifications: whether you're told when someone reacts to your message (server/reactionPushes.js).

Needs: `i18n/index.js`, `utils/errors.js`, `utils/preferences.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | radio | 27 | missing | by hand |

### `components/AppUpdateSettings.jsx`

**missing** · 78 lines · Settings card: which version this device runs, and a manual "Check for updates".

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/desktop.js`, `utils/formatBytes.js`, `utils/appUpdate.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Updating… / Update now” | 66 | missing | by hand |
| click | button “Check for updates” | 70 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| The Android app from Google Play (the one from updates.voicaw.com updates itself). | missing | line 50 |

### `components/AccountSecuritySettings.jsx`

**missing** · 135 lines · Settings → My Account: change password, and make a (new) recovery code, a card each.

Needs: `hooks/useAuth.js`, `i18n/index.js`, `utils/errors.js`, `services/authService.js`, `components/RecoveryCodeDisplay.jsx`

Verify: `npx vitest run src/components/AccountSecuritySettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| submit | form “Change password” | 59 | missing | unit |
| submit | form “Make a recovery code” | 111 | missing | by hand |
| change | password “Your password” | 112 | missing | unit |
| click | button “Cancel” | 124 | missing | by hand |
| click | button “Make a new recovery code / Set up a recovery code” | 128 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| AccountSecuritySettings > changes the password | missing | unit |
| AccountSecuritySettings > refuses mismatched new passwords, and shows errors | missing | unit |
| AccountSecuritySettings > sets up a recovery code with the password and shows it once | missing | unit |
| AccountSecuritySettings > offers a new code when there is one already, and shows a wrong password | missing | unit |

### `components/TwoFactorSettings.jsx`

**missing** · 256 lines · Settings → My Account → Two-factor (server/twoFactor.js): off until turned on.

Needs: `hooks/useAuth.js`, `i18n/index.js`, `utils/errors.js`, `services/authService.js`, `utils/saveFile.js`

Verify: `npx vitest run src/components/TwoFactorSettings.test.jsx`; `node e2e/twofactor.mjs`, `node e2e/recovery.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “New backup codes” | 56 | missing | unit |
| click | button “Turn off two-factor” | 58 | missing | unit |
| click | button “Set up two-factor” | 65 | missing | unit |
| submit | form “Set up two-factor” | 132 | missing | unit |
| change | input “Six-digit code” | 140 | missing | unit |
| change | password “Your password” | 149 | missing | unit |
| click | button “Cancel” | 160 | missing | by hand |
| submit | form `.account-security-form` | 187 | missing | by hand |
| change | password “Your password” | 188 | missing | unit |
| change | input “Six-digit code or backup code” | 198 | missing | unit |
| click | button “Cancel” | 210 | missing | by hand |
| click | button “Copied / Copy” | 245 | missing | by hand |
| click | button “Save as file” | 246 | missing | by hand |
| change | checkbox | 249 | missing | by hand |
| click | button “Done” | 252 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| TwoFactorSettings > sets it up: QR code and key, then a code and the password, then the backup codes | missing | unit |
| TwoFactorSettings > shows why it could not turn on | missing | unit |
| TwoFactorSettings > turns off with the password and a code | missing | unit |
| TwoFactorSettings > makes new backup codes | missing | unit |
| null, 'setup', 'disable', 'backup' (new backup codes), or { codes } while they're shown. | missing | line 19 |
| The authenticator app's QR code for 'uri' (qrcode-generator, loaded when first shown), as an SVG of its modules. | missing | line 80 |
| The backup codes, shown once, with copy / save buttons. | missing | line 216 |

### `components/DeleteAccountSettings.jsx`

**missing** · 104 lines · Settings: delete your account (server/accounts.js).

Needs: `hooks/useAuth.js`, `contexts.js`, `i18n/index.js`, `utils/errors.js`, `services/authService.js`

Verify: `npx vitest run src/components/DeleteAccountSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Delete account” | 59 | missing | unit |
| submit | form “Delete account” | 62 | missing | unit |
| change | checkbox | 78 | missing | by hand |
| change | password “Your password” | 83 | missing | unit |
| click | button “Cancel” | 97 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| DeleteAccountSettings > deletes with the password, then logs out | missing | unit |
| DeleteAccountSettings > lists owned guilds and only goes ahead once deleting them is ticked | missing | unit |
| DeleteAccountSettings > shows the server's list when it says you own guilds, and the error | missing | unit |
| What the server said you own, when it refused (the guild list can lag behind). | missing | line 21 |

### `components/DeviceSettings.jsx`

**missing** · 8 lines · Settings → Devices: the logged-in devices, logging one or all others out.


Verify: `cargo test -p voicaw-screens`; `npx vitest run src/components/DeviceSettings.test.jsx`; `node e2e/devices.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | Log out (one device) |  | missing | unit |
| click | Log out all other devices, which asks first |  | missing | unit |
| click | Confirm in the dialog (greyed out while it works; an error stays in the dialog) |  | missing | unit |
| click | Cancel, × or outside the dialog |  | missing | by hand |
| key | Escape closes the dialog |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| DeviceSettings > lists every device, marking this one and the ones online | missing | unit |
| DeviceSettings > logs one device out | missing | unit |
| DeviceSettings > logs every other device out after asking | missing | unit |
| DeviceSettings > says when the list cannot be loaded | missing | unit |
| DeviceSettings > keeps the dialog open with what went wrong, and closes it on Escape | missing | unit |
| DeviceSettings > draws dates again when how they are shown changes | missing | unit |
| DeviceSettings > leaves the page when closed, answers still on their way included | missing | unit |
| Names browsers and systems from the user agent | missing | `device_name.rs` |
| Names our own desktop and Android apps | missing | `device_name.rs` |
| Copes with no user agent, or one it doesn't know | missing | `device_name.rs` |

### `components/VoiceRegionsAdmin.jsx`

**missing** · 214 lines · A region's flag, drawn as Twemoji (Windows has no flag emoji in its font).

Needs: `i18n/index.js`, `utils/errors.js`, `utils/api.js`, `components/Icon.jsx`, `components/EmojiPicker.jsx`, `components/MessageReactions.jsx`, `utils/reactionPickerPosition.js`

Verify: `node e2e/regions.mjs`; no test of its own; through `src/components/AdminSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| mousedown, click | button “Change the flag / Choose a flag” | 34 | missing | regions.mjs |
| click | button “Remove” | 50 | missing | regions.mjs |
| change | text | 96 | missing | by hand |
| submit | form `.voice-region-form` | 101 | missing | regions.mjs |
| click | button “Cancel” | 121 | missing | by hand |
| click | button “Cancel” | 181 | missing | by hand |
| click | button “Remove” | 182 | missing | regions.mjs |
| click | button “Make default” | 189 | missing | regions.mjs |
| click | button “Edit” | 193 | missing | regions.mjs |
| click | button “Remove” | 195 | missing | regions.mjs |
| click | button “Add a region” | 208 | missing | regions.mjs |

| Behaviour or edge case | Status | From |
|---|---|---|
| The picker's place (the button's rect), while it's open. | missing | line 24 |
| Don't let the open picker's outside-click handler close it before this toggles. | missing | line 39 |
| Adding or editing a region. The main one ('builtin') only has a name and a flag here: its server is server/.env's. | missing | line 65 |

### `components/StorageAdmin.jsx`

**missing** · 118 lines · Below this share of the drive free, the figure turns to a warning.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/api.js`, `utils/formatBytes.js`

Verify: `npx vitest run src/components/StorageAdmin.test.jsx`; `node e2e/storage.mjs`, `node e2e/signups.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Checking… / Refresh” | 110 | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| StorageAdmin > shows free space, each bucket and everything else on the drive | missing | unit |
| StorageAdmin > lists other buckets when the store has them, and warns when nearly full | missing | unit |
| StorageAdmin > says so when the store doesn't report its space | missing | unit |
| StorageAdmin > Refresh asks the store again | missing | unit |
| StorageAdmin > shows an error when the request fails | missing | unit |

### `components/AdminSettings.jsx`

**missing** · 657 lines · App invites (server/signups.js): how long one lasts and how many sign-ups it lets in.

Needs: `hooks/useAuth.js`, `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `utils/errors.js`, `utils/api.js`, `utils/ws-client.js`, `utils/guildDisplay.js`, `components/VoiceRegionsAdmin.jsx`, `components/StorageAdmin.jsx`

Verify: `npx vitest run src/components/AdminSettings.test.jsx`; `node e2e/signups.mjs`, `node e2e/testers.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select `.form-select` | 66 | missing | by hand |
| click | button “Go back to {{env}} from server/.env / Use default” | 78 | missing | by hand |
| submit | form `.admin-setting` | 120 | missing | signups.mjs |
| change | password / text “Enter a new value to replace it / Enter a value” | 133 | missing | by hand |
| click | button “Go back to {{env}} from server/.env / Clear” | 145 | missing | unit |
| click | button “Remove” | 197 | missing | unit |
| submit | form `.admin-setting-row` | 204 | missing | by hand |
| change | text “Username” | 205 | missing | signups.mjs |
| click | button “Approve” | 263 | missing | unit |
| click | button “Decline” | 266 | missing | unit |
| click | button “Hide history / Show history” | 356 | missing | unit |
| click | button “Delete” | 367 | missing | unit |
| click | button “Load more” | 376 | missing | unit |
| change | select `.form-select` | 430 | missing | by hand |
| change | select `.form-select` | 436 | missing | by hand |
| click | button “Create invite” | 440 | missing | unit |
| click | button “Copied / Copy” | 462 | missing | unit |
| click | button “Revoke” | 465 | missing | unit |
| click | button “Not added / Mark added” | 550 | missing | unit |
| click | button “Remove” | 558 | missing | unit |
| click | button “Copied / Copy waiting emails” | 567 | missing | unit |
| key | `signupMode` |  | missing | unit |
| key | `signupReason` |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| AdminSettings > shows nothing to non-admins | missing | unit |
| AdminSettings > replaces a secret without showing it, and goes back to .env | missing | unit |
| AdminSettings > lists admins; others can be removed, not yourself | missing | unit |
| AdminSettings > picks the sign-up mode from a menu, saved at once | missing | unit |
| AdminSettings > approves and declines sign-up requests, and reloads when a new one comes | missing | unit |
| AdminSettings > creates invites (copying the link) and revokes them | missing | unit |
| AdminSettings > lists Android tester requests, waiting first, to mark added, copy or remove | missing | unit |
| AdminSettings > shows why someone wants to join, and the reason setting only while sign-ups need approval | missing | unit |
| AdminSettings > shows the history of sign-up and tester requests on asking, pages it and deletes from it | missing | unit |
| One app-wide setting. Secrets are never sent back: you can replace or clear one, not read it. | missing | line 95 |
| The admin who decided a sign-up request (gone from the server: "an admin"). | missing | line 301 |
| Requests already dealt with (sign-ups approved or declined, Android testers removed), kept a year on the server: shown on asking, newest first, a page at a time, each one… | missing | line 304 |
| App invites: links that let someone sign up (when sign-ups need one) or skip the wait for approval. | missing | line 385 |
| People asking on voicaw.com to join the Android app's closed test on Google Play (server/routes/testerRequests.js): an admin adds the emails to Play's tester list by hand, then… | missing | line 478 |
| Settings → Admin: app-wide settings, only shown to global admins (the server says who). | missing | line 593 |
| 403: not an admin, nothing to show | missing | line 610 |
| Asking why they want to join only matters while sign-ups need approval. | missing | line 640 |

### `components/DateTimeSettings.jsx`

**missing** · 35 lines · Settings → Date & time: how dates and times are shown on this device (utils/dateFormat).

Needs: `i18n/index.js`, `utils/dateFormat.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select | 18 | missing | by hand |
| change | select | 25 | missing | by hand |

### `components/SpellcheckSettings.jsx`

**missing** · 53 lines · Settings → Spellcheck (not on a phone, whose keyboard checks spelling itself): underline misspelled words while typing, in which language (both on this device, utils/spellcheck), and the words you've added to your dictionary (your account's, encrypted: spellcheck/personalDictionary).

Needs: `i18n/index.js`, `components/Icon.jsx`, `utils/spellcheck.js`, `spellcheck/personalDictionary.js`

Verify: `node e2e/textmenu.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 21 | missing | by hand |
| change | select | 26 | missing | by hand |
| click | button “Remove {{word}}” | 40 | missing | by hand |

### `components/PrivacySettings.jsx`

**missing** · 134 lines · Settings → Privacy: choices that trade a little privacy for convenience, on this device (utils/privacy; notification previews in services/settingsStore, which the service worker reads).

Needs: `i18n/index.js`, `services/settingsStore.js`, `utils/privacy.js`, `components/Icon.jsx`, `services/linkRules.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 28 | missing | by hand |
| change | checkbox | 40 | missing | by hand |
| change | checkbox | 51 | missing | by hand |
| change | checkbox | 62 | missing | by hand |
| change | checkbox | 73 | missing | by hand |
| change | checkbox | 84 | missing | by hand |
| change | checkbox | 96 | missing | by hand |
| change | checkbox | 107 | missing | by hand |
| change | checkbox | 121 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| null until IndexedDB answers (the switch waits, so a click can't be undone by the load). | missing | line 15 |

### `components/StorageSettings.jsx`

**missing** · 134 lines · What the browser says this site stores in all: { usage, quota } (bytes), or null.

Needs: `i18n/index.js`, `utils/android.js`, `utils/privacy.js`, `services/offlineCopy.js`, `utils/desktop.js`, `services/searchIndex.js`, `components/Icon.jsx`, `utils/formatBytes.js`

Verify: `node e2e/offline.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 87 | missing | by hand |
| click | button “Clear” | 97 | missing | by hand |
| change | checkbox | 103 | missing | by hand |
| click | button “Clear” | 113 | missing | by hand |
| click | button “Ask to keep it” | 124 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Whether the browser keeps this site's storage when space runs low: true / false, or null where it doesn't say (and the desktop and Android apps, whose storage is their own). | missing | line 22 |
| Settings → Privacy → Storage on this device: how much Voicaw keeps here, the offline copy (services/offlineCopy.js) and the search copy (services/searchIndex.js), each with its… | missing | line 33 |

### `components/BlockedUsers.jsx`

**missing** · 51 lines · Settings → Privacy → Blocked: everyone you've blocked (utils/blocks.js), each with Unblock, then the webhooks you've blocked (with their guild).

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `utils/blocks.js`

Verify: `node e2e/blockmenu.mjs`, `node e2e/login.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Unblock” | 27 | missing | blockmenu.mjs |
| click | button “Unblock” | 41 | missing | blockmenu.mjs |

### `components/AuthorisedApps.jsx`

**missing** · 60 lines · Settings → Authorised apps: the websites you've logged in to with Voicaw (server/oauth.js), each with Remove, which ends its access at once.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Avatar.jsx`, `services/developerService.js`

Verify: `node e2e/blockmenu.mjs`, `node e2e/login.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Remove” | 49 | missing | login.mjs |

### `components/AdminReports.jsx`

**missing** · 175 lines · Where a report's message was, in words (and a link for a guild's).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/ws-client.js`, `utils/guildDisplay.js`, `components/guild/ConfirmDialog.jsx`, `services/reportService.js`, `utils/adminUsers.js`

Verify: `node e2e/moderation.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Dismiss” | 71 | missing | by hand |
| click | button “Delete message” | 75 | missing | by hand |
| click | button “Suspend” | 80 | missing | moderation.mjs |
| click | button “Lift” | 132 | missing | moderation.mjs |
| change | textarea `.form-control` | 168 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Settings → Admin → Reports (global admins): open reports, suspended accounts, and what was done lately (server/routes/reports.js). | missing | line 89 |

### `components/ProfileVisibilitySettings.jsx`

**missing** · 35 lines · Settings → Privacy → Your profile: which of your profile's tabs others see (UserProfile): your activity (the games you played; off also deletes their history and records no more), mutual friends, mutual guilds.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/preferences.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 25 | missing | by hand |

### `components/ImportedMessagesSettings.jsx`

**missing** · 86 lines · Settings → Privacy → Imported messages: the guilds whose history imports show you as the author of old messages (docs/guilds.md, History imports), each one unlinked here or all at once (they then show the archive's name, as if nobody had linked you), and whether future imports may link you at all (server/preferences.js importOptOut, off by default).

Needs: `i18n/index.js`, `utils/errors.js`, `components/guild/ConfirmDialog.jsx`, `services/historyImport/importService.js`, `utils/preferences.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Unlink” | 51 | missing | by hand |
| click | button “Unlink me from all imported messages” | 57 | missing | by hand |
| change | checkbox | 63 | missing | by hand |

### `components/ContentSettings.jsx`

**missing** · 43 lines · Settings → Content: what's covered in messages, and whether bots may message you.

Needs: `i18n/index.js`, `utils/errors.js`, `utils/preferences.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 19 | missing | by hand |
| change | checkbox | 26 | missing | by hand |
| change | checkbox | 33 | missing | by hand |

### `components/ThemeSettings.jsx`

**missing** · 110 lines · A little picture of a theme in its own colours: data-theme-preview gives it that theme's tokens (voicaw.css), so it's drawn from the real values.

Needs: `i18n/index.js`, `utils/theme.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| keydown | div “Theme” | 69 | missing | by hand |
| click | button `.theme-option` | 71 | missing | by hand |
| change | checkbox | 103 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Settings → Appearance: the theme, on this device only (utils/theme). | missing | line 51 |

### `components/MessageDisplaySettings.jsx`

**missing** · 32 lines · Settings → Appearance: cozy or compact messages, on this device only (utils/messageDisplay).

Needs: `i18n/index.js`, `utils/messageDisplay.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | radio | 19 | missing | by hand |

### `components/MessageDoubleClickSettings.jsx`

**missing** · 45 lines · Settings → Appearance: what double-clicking (or double-tapping) a message does, on this device only (utils/messageDoubleClick.js): nothing, reply, or react with the emoji picked here.

Needs: `i18n/index.js`, `utils/messageDoubleClick.js`, `components/StatusEmojiButton.jsx`

Verify: `node e2e/doubleclick.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | radio | 22 | missing | by hand |

### `components/PipSettings.jsx`

**missing** · 31 lines · Settings → Appearance → Picture in picture, on this device only (utils/pipPrefs.js): whether a video from a message plays on in the corner when you leave it (on by default), and also when it's scrolled out of view (off by default).

Needs: `i18n/index.js`, `utils/pipPrefs.js`

Verify: `npx vitest run src/components/PipSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 14 | missing | by hand |
| change | checkbox | 19 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Settings → Picture in picture > keeps videos playing on leaving by default, not on scrolling | missing | unit |
| Settings → Picture in picture > saves each on this device; scrolling only counts with the first on | missing | unit |

### `components/LanguageSettings.jsx`

**missing** · 23 lines · Settings → Language: the app's language on this device (i18n/index.js).

Needs: `i18n/index.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select | 12 | missing | by hand |

### `components/SoundSettings.jsx`

**missing** · 59 lines · Settings → Sounds: the app's sound effects (sounds/), on this device: a volume, and each sound on or off, with a button to hear it.

Needs: `i18n/index.js`, `sounds/soundList.js`, `sounds/sounds.js`, `components/Icon.jsx`

Verify: `node e2e/sounds.mjs`, `node e2e/iphonesounds.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change, pointerup, keyup | range “Sound volume” | 17 | missing | by hand |
| change | checkbox | 34 | missing | by hand |
| click | button “Play {{sound}}” | 44 | missing | by hand |

### `components/CameraSettings.jsx`

**missing** · 93 lines · The camera part of Settings → Voice & video: which camera (voice/videoSettings.js), and a preview of it (mirrored, as your own tile shows it).

Needs: `i18n/index.js`, `voice/audioSettings.js`, `voice/videoSettings.js`

Verify: no test of its own; through `src/components/Settings.test.jsx`; on screen through `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select “Camera” | 65 | missing | by hand |
| click | button “Stop testing / Test camera” | 81 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| names show once the page may use the camera | missing | line 44 |

### `components/VoiceSettings.jsx`

**missing** · 437 lines · [setting, label key, hint key]

Needs: `i18n/index.js`, `utils/desktop.js`, `voice/noise/gate.js`, `voice/pushToTalkKeys.js`, `voice/audioSettings.js`, `voice/noise/noiseStages.js`, `voice/pushToTalk.js`, `voice/voiceClient.js`, `components/voice/StreamQualityPicker.jsx`, `voice/micTest.js`, `components/CameraSettings.jsx`

Verify: `node e2e/voicesettings.mjs`, `node e2e/noise.mjs`, `node e2e/pushtotalk.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | select “Input device” | 167 | missing | voicesettings.mjs |
| change | select “Output device” | 183 | missing | voicesettings.mjs |
| change | range “Input volume” | 199 | missing | voicesettings.mjs |
| change | range “Output volume” | 211 | missing | voicesettings.mjs |
| click | button “Allow it” | 224 | missing | voicesettings.mjs |
| click | button “Stop testing / Let's check” | 231 | missing | voicesettings.mjs |
| change | radio | 255 | missing | by hand |
| change | radio | 279 | missing | by hand |
| click | button “Push to talk key” | 298 | missing | by hand |
| click | button “Clear” | 309 | missing | by hand |
| change | range “Release delay” | 327 | missing | by hand |
| change | checkbox | 345 | missing | by hand |
| change | range “Input sensitivity” | 358 | missing | noise.mjs |
| change | checkbox | 389 | missing | by hand |
| change | checkbox | 401 | missing | by hand |
| change | range | 410 | missing | by hand |
| click | button “Reset voice settings” | 432 | missing | voicesettings.mjs |
| key | `Escape` |  | missing | by hand |
| key | `Backspace` |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |
| listens | `mousedown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Settings → Voice & video: microphone (not on phones and tablets) and speakers (where the browser can choose) on this device (voice/audioSettings.js), a microphone test, the… | missing | line 51 |
| Browsers only name devices once the page may use the microphone. | missing | line 78 |
| Testing mutes and deafens you (in a call too) until it stops; a restart below doesn't let go in between. | missing | line 89 |
| Choosing the push to talk key: the next key or mouse button (middle, back, forward) it can use; Escape cancels, Backspace clears it. | missing | line 122 |

### `components/DesktopAppSettings.jsx`

**missing** · 141 lines · Settings → Desktop App (only in the desktop app): closing to the tray, starting at login, updating automatically (electron/updater.js), sharing what you're playing (Rich Presence, electron/richPresence.js), the in-game overlay (electron/overlay.js: on/off and its corner) and global shortcuts (mute, deafen, the overlay's).

Needs: `i18n/index.js`, `utils/desktop.js`

Verify: `npx vitest run src/components/DesktopAppSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | checkbox | 66 | missing | by hand |
| change | checkbox | 71 | missing | by hand |
| change | checkbox | 76 | missing | by hand |
| change | checkbox | 83 | missing | by hand |
| change | checkbox | 92 | missing | by hand |
| change | select | 99 | missing | by hand |
| click | button “Press a key… / Not set” | 116 | missing | unit |
| click | button “Clear” | 125 | missing | unit |
| key | `Escape` |  | missing | unit |
| key | `Backspace` |  | missing | by hand |
| key | `Delete` |  | missing | by hand |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| DesktopAppSettings > shows and changes the app settings | missing | unit |
| DesktopAppSettings > turns automatic updates off | missing | unit |
| DesktopAppSettings > records a shortcut from the next key press with a modifier | missing | unit |
| DesktopAppSettings > says when another app has the key, and Escape cancels recording | missing | unit |
| DesktopAppSettings > turns the in-game overlay on and off, picks its corner and shows its shortcut | missing | unit |
| DesktopAppSettings > has no overlay settings in a copy of the app without one | missing | unit |

### `components/AndroidAppSettings.jsx`

**missing** · 79 lines · Settings → Android App (only in the Android app): whether calls may ring over the lock screen (Android 14+ lets people turn that off), and Android's own notification settings (each kind of notification is a channel there, with its own sound).

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/android.js`

Verify: `node e2e/android.mjs`; no test of its own; through `src/components/Settings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Allow full-screen calls” | 33 | missing | android.mjs |
| click | button “Open Android's notification settings” | 39 | missing | by hand |
| click | button “Refresh” | 73 | missing | by hand |
| listens | `visibilitychange` on document |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Read again on return from Android's settings. | missing | line 12 |
| What became of the last pushes this phone got (mobile/.../PushLog.java), to see where a notification that never showed got stuck: no messages or names, only times and outcomes. | missing | line 47 |

### `components/Settings.jsx`

**missing** · 471 lines · Whether a subsection matches the search: every word in its title, keywords or page's title.

Needs: `hooks/useAuth.js`, `contexts.js`, `utils/mobilePanes.js`, `i18n/index.js`, `utils/profiles.js`, `utils/android.js`, `utils/desktop.js`, `voice/voiceClient.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/guild/ConfirmDialog.jsx`, `utils/userProfile.js` and 30 more

Verify: `npx vitest run src/components/Settings.test.jsx`; `node e2e/settings.mjs`, `node e2e/adminalerts.mjs`, `node e2e/sidebar.mjs`, `node e2e/guildsettings.mjs` (and 19 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.settings-nav-item` | 328 | missing | unit |
| click | button `.settings-nav-sub` | 343 | missing | unit |
| click | button “Edit Profile” | 365 | missing | unit |
| change, keydown | search “Search settings” | 379 | missing | unit |
| click | button “Clear search” | 388 | missing | by hand |
| click | button `.settings-nav-item` | 396 | missing | unit |
| click | button “Developer Portal” | 422 | missing | unit |
| click | button “Log Out” | 426 | missing | unit |
| key | `Escape` |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| Settings pages > lists the pages in groups, then About, Developer Portal and Log Out | missing | unit |
| Settings pages > opens on My Account, its subsections under it and no other page's | missing | unit |
| Settings pages > a page opens on its own, and a subsection scrolls to its part | missing | unit |
| Settings pages > lists Appearance's subsections: the theme, seasonal themes and how messages are shown, what double-clicking one does, picture in picture | missing | unit |
| Settings pages > takes the old one-page Settings' links to the page holding that section | missing | unit |
| Settings pages > takes an old link to a section that was split or renamed by its alias | missing | unit |
| Settings pages > asks before logging out | missing | unit |
| Settings pages > Developer Portal goes to the portal, with no page in Settings | missing | unit |
| Settings pages > lists Admin and Reports for admins | missing | unit |
| Settings pages > counts what's waiting beside Admin and Reports, and their subsections | missing | unit |
| Settings search and date formats > search lists the matching subsections with their page, and opens one | missing | unit |
| Settings search and date formats > search finds subsections inside one page's card | missing | unit |
| Settings search and date formats > has your name and Edit Profile above the search, whatever is searched, opening your full profile | missing | unit |
| Settings search and date formats > opens your full profile for the old Edit Profile address, over Settings | missing | unit |
| Settings search and date formats > changes the date and time formats | missing | unit |
| Settings search and date formats > turns spellcheck off and on for this device | missing | unit |
| Settings (/settings/&lt;page>#&lt;subsection>): a page per category (My Account, Voice & Video...), listed in a column that also searches every page's subsections. | missing | line 62 |
| Phones check spelling in their own keyboard. | missing | line 136 |
| Listed once the server says you're an admin; AdminSettings shows nothing to others. | missing | line 171 |
| Sign-up and tester requests waiting (utils/adminAlerts), a count beside it until dealt with. | missing | line 174 |
| Reports and suspended accounts (AdminReports.jsx), for admins only like the one above. | missing | line 185 |
| The page in the URL: /settings/&lt;id>. /settings alone is My Account (behind the list, on a phone). | missing | line 268 |
| Going to a page (and subsection): on a phone it slides over the list, the move replacing the list's history entry (useSwipePanes adds the page's own over it, so Back shows the… | missing | line 274 |
| The old Edit Profile page: your full profile, over Settings. | missing | line 281 |
| The old one-page Settings' links (/settings#devices): the page with that subsection. | missing | line 289 |
| On a phone /settings alone is the list: slide to it if a page was showing (something went to /settings from a page, before its entry is marked as the page's). | missing | line 299 |
| A subsection in the URL scrolls to it (again each time it's picked, a new location key); a page alone opens at its top. | missing | line 305 |
| The open page's subsections (a computer's, and not a lone one). | missing | line 337 |

### `components/PhoneNotificationSettings.jsx`

**missing** · 30 lines · Settings → Notifications, “Notifications on your phone”: how long after your last input here it stays quiet.

Verify: `npx vitest run src/components/PhoneNotificationSettings.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| change | 1 to 10 minutes (`phonePushMinutes`) |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| Is 5 minutes until changed, and saves the choice to the account | missing | unit |

### `components/developers/CopyField.jsx`

**missing** · 42 lines · A read-only value (an id, a token, a link) with a Copy button.

Needs: `i18n/index.js`

Verify: no test of its own; through `src/components/developers/DeveloperPortal.test.jsx`; on screen through `node e2e/login.mjs`, `node e2e/avatarcrop.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| focus | input `.form-control` | 26 | missing | by hand |
| click | button “Copied / Copy” | 34 | missing | by hand |

### `components/developers/ApplicationPage.jsx`

**missing** · 493 lines · What a new invite link asks for until changed: enough to read and talk.

Needs: `i18n/index.js`, `utils/dateFormat.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/guild/GuildIcon.jsx`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `components/ImageCropper.jsx`, `utils/pictureData.js`, `services/developerService.js`, `utils/botPermissions.js` and 2 more

Verify: `node e2e/login.mjs`, `node e2e/avatarcrop.mjs`, `node e2e/bots.mjs`; no test of its own; through `src/components/developers/DeveloperPortal.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button `.dev-tab` | 79 | missing | by hand |
| submit | form `.dev-form` | 154 | missing | by hand |
| click | button “Upload picture” | 158 | missing | by hand |
| click | button “Remove picture” | 162 | missing | by hand |
| change | file | 166 | missing | by hand |
| change | input `.form-control` | 171 | missing | by hand |
| change | textarea `.form-control` | 174 | missing | by hand |
| click | button “Delete Application” | 198 | missing | by hand |
| click | button “Cancel” | 206 | missing | login.mjs |
| click | button “Delete” | 207 | missing | by hand |
| click | button “Reset Token” | 269 | missing | bots.mjs |
| change | checkbox | 273 | missing | by hand |
| click | button “Cancel” | 292 | missing | login.mjs |
| click | button “Reset Token” | 293 | missing | bots.mjs |
| click | button “Remove” | 336 | missing | login.mjs |
| click | button “Cancel” | 349 | missing | login.mjs |
| click | button “Remove” | 350 | missing | login.mjs |
| click | button “Reset Secret / Make Secret” | 420 | missing | login.mjs |
| click | button “Remove {{uri}}” | 437 | missing | by hand |
| submit | form `.dev-redirect-add` | 450 | missing | by hand |
| change | url “Redirects” | 451 | missing | by hand |
| change | select “Redirects” | 467 | missing | by hand |
| click | button “Cancel” | 482 | missing | login.mjs |
| click | button “Reset Secret” | 483 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| A token just made (on creation, or by Reset Token): shown until the page is left. | missing | line 38 |
| The token came in the history entry: gone from it, so going back doesn't show it again. | missing | line 42 |
| Login with Voicaw (server/oauth.js): the client id, a client secret shown once, and the redirect URIs people may be sent back to. | missing | line 361 |
| just made: shown until the page is left | missing | line 365 |

### `components/developers/DeveloperPortal.jsx`

**missing** · 128 lines · The developer portal (/developers): your applications (bots), and making a new one; with an application id (/developers/applications/:appId), that application's settings.

Needs: `i18n/index.js`, `utils/profiles.js`, `components/Icon.jsx`, `utils/guildDisplay.js`, `components/Avatar.jsx`, `components/guild/Modal.jsx`, `services/developerService.js`, `components/developers/DeveloperPage.jsx`, `components/developers/ApplicationPage.jsx`

Verify: `npx vitest run src/components/developers/DeveloperPortal.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “New Application” | 47 | missing | unit |
| click | button “Open {{name}}” | 58 | missing | by hand |
| click | button “Cancel” | 104 | missing | by hand |
| submit | form | 111 | missing | by hand |
| change | input “My Bot” | 113 | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| DeveloperPortal > lists your applications, and makes a new one, showing its token once | missing | unit |
| DeveloperPortal > resets the token after asking, and shows the new one | missing | unit |
| DeveloperPortal > builds the invite link from the ticked permissions, with Discord's bits | missing | unit |
| DeveloperPortal > saves the name and description, and deletes after asking | missing | unit |

## Phase 14: The app around it all

The frame that mounts everything, start-up, and the desktop app's overlay. Needs phases 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 12, 13.

### `components/UserMenu.jsx`

**partial** · 187 lines · The menu the user panel's left side opens (above it): your picture, name and custom status (its emoji button, always shown, opens the picker; click the text to change it: Enter or clicking away saves it with the emoji, Escape cancels, ✕ clears both), Edit Profile, Copy User ID and Log out.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/errors.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `utils/copyId.js`, `hooks/useBackCloses.js`, `hooks/usePresence.js`, `components/StatusIcon.jsx`, `utils/userProfile.js`, `components/StatusEmojiButton.jsx` and 1 more

Verify: `node e2e/copyids.mjs`, `node e2e/statusemoji.mjs`, `node e2e/userprofile.mjs`, `node e2e/desktoplogin.mjs` (and 1 more scripts that touch it); no test of its own; through `src/components/UserPanel.test.jsx`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| contextmenu | div “Your account” | 96 | done | by hand |
| click | button “Open profile” | 98 | missing | by hand |
| click | button `.user-menu-name` | 103 | missing | by hand |
| click | button `.user-menu-username` | 104 | missing | by hand |
| change, blur, keydown | input “Custom status” | 119 | done | statusemoji.mjs |
| click | button “Change your custom status” | 146 | done | by hand |
| click | button “Clear custom status” | 155 | done | by hand |
| click | button “Edit Profile” | 166 | missing | copyids.mjs |
| click | button “Copy User ID” | 169 | done | copyids.mjs |
| click | button “Log out” | 179 | done | copyids.mjs |
| key | `Escape` |  | done | by hand |
| key | `Enter` |  | done | by hand |
| listens | `mousedown` on document |  | done | by hand |
| listens | `touchstart` on document |  | n/a (the toolkit gives touches as presses) | by hand |
| listens | `keydown` on window |  | done | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Enter or Escape already ended this edit (so blur doesn't) | done | line 37 |
| Always there: picking saves at once, or goes with the text while it's edited. | done | line 106 |
| Moving to the emoji button or its picker isn't leaving the edit. | done | line 129 |

### `components/UserPanel.jsx`

**partial** · 77 lines · You, at the bottom of the sidebar (like Discord): profile picture, name, and under it your custom status (emoji and text) while connected, otherwise whether this device is connected, with mute, deafen (voice) and the settings button.

Needs: `contexts.js`, `i18n/index.js`, `utils/profiles.js`, `utils/ws-client.js`, `components/Icon.jsx`, `components/Avatar.jsx`, `components/CustomStatus.jsx`, `components/voice/VoiceControls.jsx`, `components/UserMenu.jsx`, `utils/adminAlerts.js`, `hooks/useAdminAlerts.js`

Native: `app/src/user_panel.rs`. `node native/compare/account.mjs`, `compare/calls.mjs`. What waits for an admin comes with E5.

Verify: `npx vitest run src/components/UserPanel.test.jsx`; `node e2e/copyids.mjs`, `node e2e/safearea.mjs`, `node e2e/adminalerts.mjs`, `node e2e/statusemoji.mjs` (and 20 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click, contextmenu | button “Your account” | 40 | done | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| UserPanel > shows your picture, name and connection, with the settings button | done | unit |
| UserPanel > counts what's waiting for an admin on the gear, until it's dealt with | missing | unit |
| UserPanel > follows the connection state | done | unit |
| UserPanel > shows your custom status under your name while connected, the connection otherwise | done | unit |
| UserPanel > shows the default picture without one (or if it fails), and a new one as soon as it changes | partial | unit |
| menu > opens from your picture and name, and closes on a second click, Escape or outside | done | unit |
| menu > opens your full profile (Edit Profile, your picture, your name) and logs out | partial | unit |
| menu > copies your user id and closes | done | unit |
| menu > gives no right-click menu on the panel or the menu | done | unit |
| menu > sets and clears your custom status | done | unit |
| menu > adds an emoji to your custom status, saved with its text | missing | unit |
| menu > shows the emoji button without editing: one click opens the picker, the pick saves at once | missing | unit |
| menu > removes the emoji alone, keeping the text | missing | unit |
| menu > keeps the status when editing is cancelled with Escape (and the menu open) | missing | unit |

### `components/Layout.jsx`

**missing** · 459 lines · The router's path as the address bar has it now (hash URLs for a page opened from a file, see App.jsx), which can be ahead of the rendered 'location'.

Needs: `contexts.js`, `utils/lastChat.js`, `utils/offlineMode.js`, `utils/profiles.js`, `utils/api.js`, `services/pushService.js`, `utils/ws-client.js`, `voice/voiceClient.js`, `services/dmService.js`, `voice/callClient.js`, `emoji/customEmojiContext.js`, `voice/soundboard.js` and 40 more

Verify: `npx vitest run src/components/Layout.test.jsx`; `node e2e/streamcorner.mjs`, `node e2e/channel-mentions.mjs`, `node e2e/paneshake.mjs`, `node e2e/panestap.mjs` (and 23 more scripts that touch it)

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| pointerdown | div `.corner-players` | 429 | done | `compare/elsewhere.mjs` |
| listens | `resize` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Layout > loads everyone's profile once on other pages, without the DM list | missing | unit |
| Layout > shows the user panel with the conversation list, and under Settings' column on a computer | missing | unit |
| Layout > fetches the DM user list on /dm routes and exposes it through LayoutContext | missing | unit |
| Layout > redirects /dm with no id to your latest conversation | missing | unit |
| Layout > redirects /dm to the Friends page when you have no conversations | missing | unit |
| Layout > doesn't redirect /dm once the app has moved on (a tapped notification that started it) | missing | unit |
| Layout > puts someone who isn't a friend in the DM list with their first message | missing | unit |
| Layout > drops a DM from the unread ones when it was read on another device | missing | unit |
| Layout > moves a conversation to the top of the DM list when you send a message in it | missing | unit |
| Layout > surfaces an error from fetchUsersList via errorUsers | missing | unit |
| Layout > loads unread DMs into context on mount | missing | unit |
| Layout > drops the unread badge when the unread DM is deleted | missing | unit |
| Layout > connects the websocket for the logged-in user | missing | unit |
| Layout push notifications > re-syncs this device's push subscription on start when notifications are allowed | missing | unit |
| Layout push notifications > does not subscribe (or prompt) on start otherwise; that needs a tap | missing | unit |
| Bumped by the DM list's Try again. | missing | line 73 |
| Check if we are on the DM page | missing | line 77 |
| Settings: its column of pages goes beside the rail (Settings puts it into 'settingsNavSlot' with a portal), so the user panel sits under it like on other pages; on a phone that's… | missing | line 85 |
| On a computer the column beside the rail (DM list, channel list, Settings) is one width, dragged by its edge and remembered per device (utils/sidebarWidth.js). | done | line 91 |
| The width saved on a wide window can be too much for a narrow one: what's shown is fitted to the window (the page keeps its minimum), and the saved width comes back when it's wide… | done | line 100 |
| Phone: the list and the chat (or Settings' column and page) are two panes, swiped between (hooks/useSwipePanes.js). /settings alone opens on the list (My Account behind it). | missing | line 111 |
| The corner players, dragged to any corner (bottom right, on a phone top right, until then). | done | line 120 |
| Conversations with bots: /dm/b/:dmId (not end-to-end encrypted; BotDm). | missing | line 137 |
| The chat the app reopens on, and the DM page the rail goes back to (utils/lastChat.js). | missing | line 144 |
| Your pins and mutes for DMs and groups. Muted ones don't light the rail or the desktop app. | missing | line 174 |
| Muted channels and guilds don't count, unless they mention you. | missing | line 198 |
| Everyone's profile (and yours) for names everywhere (utils/profiles), once per login; the users list is fetched again on DM pages below. | missing | line 233 |
| Only fetch users if we are on the DM page to avoid unnecessary API calls | missing | line 248 |
| Landing on /dm opens your latest conversation (the list is newest first), or the Friends page if you have none yet. | missing | line 256 |
| Offline mode (the offline copy, read-only): nothing to connect to; the app reloads once the server is back (OfflineBanner). | missing | line 301 |
| Notifications come from web push (service-worker.js); here just refresh the badge, and move the conversation to the top of the DM list (newest first, as the server orders it),… | missing | line 306 |
| One deleted before it was read is no longer unread. | missing | line 327 |
| Under the rail's DM button, each chat with unread messages (not muted, not the open one): its newest sender's picture, opening it. | missing | line 343 |
| The Android app: its notifications, call buttons and ongoing-call notification. | missing | line 356 |
| Back in the voice channel this tab was in when the browser threw the page away (a phone with the screen off; see resumeVoiceAfterReload). | missing | line 369 |
| The user panel (and the voice bar above it, while in voice) sits under the conversation or channel list, or Settings' column (not on e.g. an invite page). | missing | line 395 |
| DM sidebar only shows on the /dm route | missing | line 415 |
| A small player in a corner, on every page, one at a time (services/cornerSlot.js, first come first served): a watched stream no page shows, a video from a message playing on after… | missing | line 424 |
| A bot's form, when one of its commands or buttons opens one. | missing | line 438 |
| What another app shared to the Android app (the share screen). | missing | line 442 |

### `App.jsx`

**missing** · 265 lines · Loaded when first opened, not with the app (Memory and start-up in docs/desktop-and-site.md).

Needs: `hooks/useAuth.js`, `contexts.js`, `utils/mobilePanes.js`, `utils/phoneHistory.js`, `utils/lastChat.js`, `i18n/index.js`, `utils/profiles.js`, `utils/api.js`, `utils/ws-client.js`, `services/logout.js`, `components/Login.jsx`, `components/PendingApproval.jsx` and 27 more

Verify: `npx vitest run src/App.test.jsx`; `node e2e/logoutoffline.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | button “Log out on this device” | 157 | missing | unit |
| listens | `message` on navigator.serviceWor |  | missing | by hand |
| listens | `online` on window |  | missing | unit |

| Behaviour or edge case | Status | From |
|---|---|---|
| App routing > renders nothing while auth is still loading | missing | unit |
| App routing > shows the login page at "/" when logged out | missing | unit |
| App routing > redirects "/" to "/dm" when logged in | missing | unit |
| App routing > shows an unknown path as the login page when logged out | missing | unit |
| App routing > renders Settings under Layout for a logged-in user | missing | unit |
| App routing > logs out (clears storage, closes the socket, and nulls the user) when Settings triggers onLogout | missing | unit |
| App routing > can log out on this device while the server can't be reached, without asking it | missing | unit |
| App routing > logs out when logged out from another device (or the account is deleted there) | missing | unit |
| App terms of use > shows only the terms to someone who has not accepted them, then the app | missing | unit |
| App config > passes everything from /api/config (including the VAPID key) to the app | missing | unit |
| App config > asks again until the server answers (pictures need its s3Endpoint), and when back online | missing | unit |
| profile pictures > redraw once the address of the pictures is known | missing | unit |
| A path, whichever router (HashRouter puts it after the # itself). | missing | line 59 |
| The phone or computer layout, from the device. | missing | line 80 |
| Phones: chat pages replace each other in history, so Back goes as in Discord's app. | missing | line 85 |
| How soon the server's config is asked again when it couldn't be loaded, doubling up to the maximum. | missing | line 88 |
| This page's login ended while another tab logged in again: it reloads onto the new one. | missing | line 101 |
| The server's config, at start. Without it there are no profile pictures, guild icons or custom emoji (their addresses start with s3Endpoint), so it's asked again until it comes: a… | missing | line 104 |
| Left over from when the layout could be picked in Settings. | missing | line 139 |
| Phones: the app ends where the on-screen keyboard starts (see utils/keyboardViewport.js). | missing | line 145 |
| The saved login is kept while the server can't be reached; AuthProvider keeps asking. | missing | line 150 |
| The saved login can still be dropped (nothing else would: it isn't a cookie). | missing | line 156 |
| Logged in but the current terms of use not accepted yet: nothing else until they are. | missing | line 175 |
| A page opened from a file (no server to answer every route) needs hash URLs; the desktop app serves real paths (electron/protocol.js). | missing | line 184 |
| Waiting for an admin's approval (server/signups.js): only that, whatever the address. | missing | line 211 |
| Opening the app reopens the last chat viewed on this device (utils/lastChat.js); Layout goes back to /dm if it's gone since. | missing | line 218 |
| A link to a chat (a picture in one, opened from the desktop app: utils/imageLink.js) likewise opens it once you've logged in. | missing | line 249 |

### `main.jsx`

**missing** · 63 lines · Font Awesome's icon CSS (components/Icon.jsx), first so the app's own CSS can override it.

Needs: `utils/android.js`, `utils/desktop.js`, `utils/spellcheck.js`, `utils/messageDisplay.js`, `utils/appUpdate.js`, `utils/theme.js`, `App.jsx`, `AuthProvider.jsx`, `utils/nativeContextMenu.js`

Verify: by hand: nothing automatic covers it

| Behaviour or edge case | Status | From |
|---|---|---|
| The app's typeface, bundled so the desktop and Android apps have it offline (twemoji-font.css). | missing | line 19 |
| A new version waits until the user chooses to update (UpdateBanner, Settings). | missing | line 29 |
| The Android app first asks Android about notifications (one quick call), so the first render already knows (getPushStatus is synchronous: the "turn on notifications" prompt). | missing | line 54 |

### `overlay/Overlay.jsx`

**missing** · 191 lines · How long a notification stays, and how many show at once.

Needs: `i18n/index.js`, `utils/desktop.js`, `components/voice/VoiceIcons.jsx`

Verify: `npx vitest run src/overlay/Overlay.test.jsx`; `node e2e/overlay.mjs`

| Interaction | On | Line | Status | Verify |
|---|---|---|---|---|
| click | div `.overlay-backdrop` | 73 | missing | unit |
| click | button “Unmute / Mute” | 94 | missing | unit |
| click | button “Undeafen / Deafen” | 103 | missing | unit |
| click | button “Disconnect” | 112 | missing | unit |
| click | button `.overlay-toast` | 129 | missing | overlay.mjs |
| click | button `.overlay-corner` | 149 | missing | by hand |
| click | button “Open Voicaw” | 162 | missing | unit |
| click | button “Close” | 165 | missing | overlay.mjs |
| error | img `.overlay-member-avatar` | 182 | missing | by hand |
| key | `Escape` |  | missing | unit |
| listens | `keydown` on window |  | missing | by hand |

| Behaviour or edge case | Status | From |
|---|---|---|
| Overlay > shows who's in voice, who's talking and who's muted, and how to unlock it for a while | missing | unit |
| Overlay > unlocked, has the controls, the corner and Open Voicaw, and locks on Escape or the backdrop | missing | unit |
| Overlay > shows Unmute while muted or deafened | missing | unit |
| Overlay > shows notifications for a few seconds, three at most, a click opening the chat | missing | unit |
| How long "Press … to unlock" shows when it appears. | missing | line 14 |
| The desktop app's in-game overlay (electron/overlay.js), drawn from what the app sends ('bridge', electron/overlayPreload.js). | missing | line 17 |

### `overlay/main.jsx`

**missing** · 10 lines · The desktop app's in-game overlay page (overlay.html, electron/overlay.js): drawn from what the app sends it (window.voicawOverlay, electron/overlayPreload.js), nothing else.

Needs: `overlay/Overlay.jsx`

Verify: by hand: nothing automatic covers it
