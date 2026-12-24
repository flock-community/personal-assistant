function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    var t = app.toDos.byId(args.id);
    var trashed = app.lists.byName("Trash").toDos.id().indexOf(args.id) !== -1;
    return JSON.stringify(serializeToDo(t, trashed));
}
