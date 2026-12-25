import UIKit

/// The same shop as Main.java, for the iPhone simulator. The faults are put in on purpose; each is marked FAULT.
@main final class Shop: UIResponder, UIApplicationDelegate {
    func application(_ a: UIApplication, configurationForConnecting s: UISceneSession, options: UIScene.ConnectionOptions) -> UISceneConfiguration { let c = UISceneConfiguration(name: nil, sessionRole: s.role); c.delegateClass = Front.self; return c }
}
final class Front: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    func scene(_ s: UIScene, willConnectTo: UISceneSession, options: UIScene.ConnectionOptions) { guard let s = s as? UIWindowScene else { return }; window = UIWindow(windowScene: s); window?.rootViewController = Page(); window?.makeKeyAndVisible() }
}
final class Page: UIViewController, UITextFieldDelegate {
    let list = UIStackView(), total = UILabel(), apples = UITextField(), pears = UITextField(), last = UITextField()
    func button(_ t: String, _ f: @escaping () -> Void) { let b = UIButton(type: .system, primaryAction: UIAction(title: t) { _ in f() }); list.addArrangedSubview(b) }
    func box(_ b: UITextField, _ hint: String) { b.placeholder = hint; b.borderStyle = .roundedRect; b.delegate = self; list.addArrangedSubview(b) }
    func textFieldShouldReturn(_ b: UITextField) -> Bool { b.resignFirstResponder() }
    override func viewDidLoad() {
        super.viewDidLoad(); view.backgroundColor = .systemBackground; let s = UIScrollView(); s.frame = view.bounds; s.autoresizingMask = [.flexibleWidth, .flexibleHeight]; view.addSubview(s); list.axis = .vertical; list.spacing = 14; list.translatesAutoresizingMaskIntoConstraints = false; s.addSubview(list)
        NSLayoutConstraint.activate([list.topAnchor.constraint(equalTo: s.contentLayoutGuide.topAnchor, constant: 10), list.bottomAnchor.constraint(equalTo: s.contentLayoutGuide.bottomAnchor), list.leadingAnchor.constraint(equalTo: s.frameLayoutGuide.leadingAnchor, constant: 20), list.trailingAnchor.constraint(equalTo: s.frameLayoutGuide.trailingAnchor, constant: -20)])
        // FAULT cut-off: the sentence does not fit on its one line.
        let note = UILabel(); note.text = "Orders placed before noon leave the same day, all others leave on the next working day."; list.addArrangedSubview(note)
        total.text = "Total: 0"; list.addArrangedSubview(total); box(apples, "Apples"); box(pears, "Pears")
        // FAULT wrong sum: it counts the pears once too often.
        button("Add up") { [self] in let p = Int(pears.text ?? "") ?? 0; total.text = "Total: \((Int(apples.text ?? "") ?? 0) + p + (p > 0 ? 1 : 0))" }
        // FAULT crash: nobody picked an address.
        button("Order") { let address: String? = nil; print(address!) }
        // FAULT dead button.
        button("Use voucher") {}
        button("Ask me") { [self] in let a = UIAlertController(title: nil, message: "Empty the basket?", preferredStyle: .alert); a.addAction(.init(title: "Yes, empty it", style: .default) { _ in self.total.text = "Total: 0, emptied" }); a.addAction(.init(title: "No", style: .cancel)); present(a, animated: true) }
        // FAULT no name: a picture button that says nothing to a screen reader.
        let i = UIButton(type: .custom, primaryAction: UIAction { [self] _ in total.text = "Total: help" }); i.backgroundColor = .orange; i.heightAnchor.constraint(equalToConstant: 40).isActive = true; list.addArrangedSubview(i)
        for n in 1...16 { let l = UILabel(); l.text = "Shelf \(n)"; list.addArrangedSubview(l) }
        // FAULT covered: nothing makes room for the keyboard.
        box(last, "Remarks"); button("Send remarks") { [self] in total.text = "Remarks: \(last.text ?? "")" }
    }
}
