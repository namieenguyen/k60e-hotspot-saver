# K60E Hotspot Saver

K60E Hotspot Saver distinguishes the user's choices for the hotspot saver and DNS fix from the effects currently visible on the phone.

## Language

### WebUI settings

**Confirmed setting**

The most recent on or off value the WebUI has verified for the hotspot saver or DNS fix. An enabled setting alone does not establish that CPU caps or DNS forwarding are active.

_Avoid_ “Active state”, “applied setting”

**Pending change**

An accepted request to turn the hotspot saver or DNS fix on or off while the WebUI is still processing it. The switch continues to show the **Confirmed setting** during this period.

_Avoid_ “Confirmed change”, “active change”

**Unconfirmed change**

A request to change the hotspot saver or DNS fix whose outcome remains unknown after the WebUI tried to verify it. The last **Confirmed setting** may now be out of date.

_Avoid_ “Failed change”, “pending change”

### CPU policy states

**Capped**

The current CPU limit matches the hotspot target and Hotspot Saver has a valid saved maximum for this policy from the current boot.

_Avoid_ “At target” as proof of ownership

**Stricter limit**

The current CPU limit is below the hotspot target and Hotspot Saver still has a valid saved maximum. The lower limit takes priority.

_Avoid_ “Thermal throttling” when the cause is unknown

**Superseded**

The current CPU limit is above the hotspot target while a valid saved maximum remains. Hotspot Saver leaves the higher limit in place during restoration.

_Avoid_ “Restored”

**Unowned**

The saved maximum is missing, invalid or from an earlier boot. A current limit that matches the hotspot target is still **Unowned** in these cases.

_Avoid_ “Unrestricted”

**Unavailable**

Hotspot Saver cannot verify the current CPU limit or its ownership. A readable limit can still have **Unavailable** ownership when the saved record exists but cannot be read.

_Avoid_ “Unowned”

**Pending restoration**

The saver should release a policy that is still **Capped** or under a **Stricter limit**, for example when the saver is paused or the hotspot is down or unreadable. Restoration can remain pending while the monitor is offline and unable to retry.

_Avoid_ “Pending change”, “actively restoring”

### DNS cleanup

**DNS opt-out**

The saved choice to turn off the hotspot DNS fix. Cleanup may still be in progress after the WebUI confirms this choice.

_Avoid_ “Cleanup complete”

**Standalone DNS conflict**

The standalone hotspot DNS fix is enabled, so Hotspot Saver must withdraw its own forwarding rules. The conflict is independent of the saved DNS preference and the progress of cleanup.

_Avoid_ “DNS opt-out”, “standalone forwarding confirmed”

**Off**

Hotspot Saver's DNS hook and private firewall chain are both confirmed absent. Existing connections may retain earlier redirects until their mappings expire.

_Avoid_ “All DNS forwarding stopped”

**Cleanup pending**

Hotspot Saver's DNS hook is still attached when its forwarding should have stopped, such as after **DNS opt-out** or during a **Standalone DNS conflict**. New client DNS queries may still be forwarded.

_Avoid_ “Forwarding confirmed”

**Partially cleaned**

The module's hotspot DNS hook is detached, but its private firewall chain remains. New queries can no longer reach the chain through that hook.

_Avoid_ “Cleanup complete”

**Unknown**

There is insufficient evidence to determine the module's DNS cleanup state.

_Avoid_ “Off”, “rules missing”
