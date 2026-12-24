// JXA cannot send the Things "move" command: it reads the parameter type "list" as an array and fails with -1700.
// AppleScript can. The values go in as parameters of the run handler, never into the source.
var MOVE_TO_LIST = 'on run {itemId, listName}\n' +
    'tell application "Things3" to move to do id itemId to list listName\n' +
    'end run';

function moveToList(item, listName) {
    var current = Application.currentApplication();
    current.includeStandardAdditions = true;
    current.runScript(MOVE_TO_LIST, { in: "AppleScript", withParameters: [item.id(), listName] });
}

function placeWhen(app, item, when) {
    if (when === "someday") {
        moveToList(item, "Someday");
    } else if (when === "anytime") {
        moveToList(item, "Anytime");
    } else if (when === "today" || when === "evening") {
        app.schedule(item, { for: new Date() });
    } else if (when === "tomorrow") {
        var tomorrow = new Date();
        tomorrow.setDate(tomorrow.getDate() + 1);
        app.schedule(item, { for: tomorrow });
    } else {
        app.schedule(item, { for: new Date(when + "T00:00:00") });
    }
}

// A caller that sees an error tries again, so a new item that could not be placed is not left behind.
function placeNew(app, item, args) {
    try {
        if (args.when) placeWhen(app, item, args.when);
        if (args.area_id) item.area = app.areas.byId(args.area_id);
    } catch (e) {
        app.delete(item);
        throw e;
    }
}
