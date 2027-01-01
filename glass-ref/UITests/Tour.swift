import XCTest

// One slow walk through every control, with a still at each rest and while held. The workflow records the screen meanwhile.
final class Tour: XCTestCase {
    func still(_ name: String) {
        Thread.sleep(forTimeInterval: 1.2)
        let a = XCTAttachment(screenshot: XCUIScreen.main.screenshot())
        a.name = name
        a.lifetime = .keepAlways
        add(a)
    }

    func testTour() {
        let app = XCUIApplication()
        app.launch()
        still("01-dock")
        app.buttons["more"].firstMatch.tap()
        still("02-menu-open")
        app.coordinate(withNormalizedOffset: CGVector(dx: 0.2, dy: 0.5)).tap()
        still("03-menu-closed")
        let bar = app.tabBars.firstMatch
        bar.buttons["Library"].tap()
        still("04-dock-second")
        // held on a tab and dragged along the dock, slowly
        bar.buttons["Library"].press(forDuration: 1.0, thenDragTo: bar.buttons["Settings"], withVelocity: .slow, thenHoldForDuration: 1.0)
        still("05-dock-after-drag")
        app.swipeUp()
        app.swipeDown()
        bar.buttons["Settings"].tap()
        still("06-controls")
        app.switches["switch"].switches.firstMatch.tap()
        still("07-switch-on")
        app.sliders["slider"].adjust(toNormalizedSliderPosition: 0.85)
        still("08-slider-moved")
        app.buttons["Artist"].tap()
        still("09-segment-third")
        app.buttons["glass"].press(forDuration: 1.5)
        app.buttons["prominent"].press(forDuration: 1.5)
        bar.buttons["Home"].tap()
        app.swipeUp()
        still("10-dock-scrolled")
    }
}
