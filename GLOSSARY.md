# K60E Hotspot Saver

The WebUI distinguishes the user's choices for the hotspot saver and DNS fix from the effects currently visible on the phone.

## Language

**Confirmed setting**

The most recent on or off value the WebUI has verified for the hotspot saver or DNS fix. An enabled setting alone does not establish that CPU caps or DNS forwarding are active.

_Avoid_ “Active state”, “applied setting”

**Pending change**

An accepted request to turn the hotspot saver or DNS fix on or off while the WebUI is still processing it. The switch continues to show the **Confirmed setting** during this period.

_Avoid_ “Confirmed change”, “active change”

**Unconfirmed change**

A request to change the hotspot saver or DNS fix whose outcome remains unknown after the WebUI tried to verify it. The last **Confirmed setting** may now be out of date.

_Avoid_ “Failed change”, “pending change”
