# Android verification

Use a test device with disposable data. Repeat on API 24 and API 35 or later. A debug build and a production build use different signing keys. Keep any device holding real data separate.

1. Launch a fresh install. Check that onboarding and permission prompts appear once, the app survives a denied notification permission, and no automatic backup appears before opting in.
2. Add a weekday habit with a reminder and a three-times-weekly habit. Change the start tab and first weekday, restart, and check that the choices persist. Complete the weekly quota and compare its per-habit rate with daily activity.
3. Grant notification permission. Test completion from a notification while the app is open, followed immediately by editing a setting. Reopen and verify both changes. Check water after a rename and after deleting it. Snooze a reminder and delete its habit. Check that the snooze stays cancelled.
4. Disable reminders, edit a time, add a habit, and re-enable. Verify the new times, custom days, skip suppression, quiet hours, and reboot recovery. Change timezone and leave the timeline open over local midnight.
5. Export and share a backup. Cancel restore, then confirm restore. Compare progress, rules, notes and alarms. Try a truncated file and check that nothing changes. Opt in to weekly backups and verify location and retention on each OS.
6. Long-press a habit and an editable field. Interrupt touches by switching apps or using a system gesture. Confirm scrolling, focus and context menus work on return. Check TalkBack labels and activation for settings and progress controls.
7. With a multi-year test history, record frame timings while scrolling the timeline and typing in search. Check graph labels and mood buckets on narrow and large displays.

## Extended features

8. Add a template, edit the unit and description, and set three distinct reminders. Check delivery and quick actions after reboot. Pause and archive it and confirm the alarms stop. Resume it and compare the older calendar.
9. Place a widget. Check off the next pending habit, advance a water counter and try an old widget after midnight. Verify the in-app count after returning from the launcher.
10. Enable app lock with device credentials configured. Test cold launch, background, recent apps, cancelled authentication, biometric fallback and a cancelled file picker. Confirm old notifications disappear and widget details and notification actions are hidden. Disable lock and repeat.
11. Type a draft, wait two seconds, change dates and restart. Check draft restoration, expand the editor, add a tag, save, search, pin, delete and undo. Try an undocked and tall keyboard with large text.
12. Swipe a row in both directions and confirm that it does not skip the habit or open editing. Drag its icon up and down in a long list and verify order after restart. Test compact mode, reduced motion, AMOLED and system appearance in landscape.
13. Compare a custom range crossing February with known activity. Switch between mood and completion views. Check the weekly share preview and cancel.
14. Under Water, set a 2250 ml goal. Add 250, 500, 750 and 1000 ml. Check 2500 ml, a full bar, no later reminder today and the next day's reset. Tap the completed ring to clear intake.
15. Set four custom times, including nonzero minutes. Change one, restart, then reboot. Verify that the previous time is silent. Restore defaults. Test 1, 2 and 3 hour intervals across midnight and a snooze into sleep hours. Check the +250 ml widget and notification actions.
16. Import a previous backup with a partially completed Water goal and an older dated target. Confirm conversion to ml and unchanged completion. Export and restore again to verify there is no second conversion.
17. Tap Today, Journal, Add Habit, Stats and Settings in the bottom bar. Verify the mood dot, selected tab, reduced motion and keyboard dismissal. Try gesture navigation, three-button navigation and landscape with large text.
18. In Stats → Calendar, set an exact count for a prior date. Switch the same entry through Skip, Mark done and Clear entry. Reopen the month and confirm that rates and streaks update.
19. Add two future targets, then remove one by date. Restart and advance the device date to the remaining change. Confirm that older check-ins retain the earlier goal.
20. Move today's upcoming normal and Water reminders to a later time, restart and verify that the old slot stays silent and tomorrow's normal time still fires. Test quiet hours and a notification action opened the next day.
21. Save a weekly review, open the previous week and return. Export and restore a backup. Verify the review text and target schedule round trip.
