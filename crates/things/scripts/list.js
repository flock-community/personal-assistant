function run(argv) {
    var args = JSON.parse(argv[0]);
    var app = Application("Things3");
    return JSON.stringify(readToDos(app.lists.byName(args.list).toDos));
}
