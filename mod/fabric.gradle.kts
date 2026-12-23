import java.time.Duration

plugins {
	id("net.fabricmc.fabric-loom")
}

val minecraft = name.removeSuffix("-fabric")
val sources = rootProject.file("src")
version = "${property("mod_version")}+$minecraft"
group = property("maven_group") as String
base.archivesName = "massif-fabric"

repositories {
	mavenCentral()
}

sourceSets {
	main {
		java.setSrcDirs(listOf(sources.resolve("main/java"), sources.resolve("$minecraft/java")))
		resources.setSrcDirs(listOf(sources.resolve("main/resources")))
	}
	test {
		java.setSrcDirs(listOf(sources.resolve("test/java")))
	}
}

// The game test is written against 26.3's screens.
if (minecraft == "26.3") fabricApi {
	// src/gametest: drives a real client (a world made, G pressed, sends of Massif written into it, undone, previewed).
	configureTests {
		createSourceSet = true
		modId = "massif-gametest"
		enableGameTests = false
		enableClientGameTests = true
		eula = true
	}
	sourceSets.named("gametest") {
		java.setSrcDirs(listOf(sources.resolve("gametest/java")))
		resources.setSrcDirs(listOf(sources.resolve("gametest/resources")))
	}
}

// G opens Massif as built in this repository (tools/task.sh cargo build -p massif-app); not in the game test,
// which writes Massif's sends itself.
tasks.named<JavaExec>("runClient") {
	val exe = if (System.getProperty("os.name").lowercase().contains("win")) ".exe" else ""
	environment("MASSIF_EXE", rootProject.file("../target/debug/massif$exe").absolutePath)
}

dependencies {
	"minecraft"("com.mojang:minecraft:$minecraft")
	implementation("net.fabricmc:fabric-loader:${property("loader_version")}")
	implementation("net.fabricmc.fabric-api:fabric-api:${property("fabric_api_version")}")

	testImplementation("org.junit.jupiter:junit-jupiter:5.11.4")
	testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

tasks.test {
	useJUnitPlatform()
	// A test that never ends fails rather than holding the machine.
	timeout = Duration.ofMinutes(5)
}

tasks.processResources {
	val version = project.version
	inputs.property("version", version)
	val minecraftVersion = minecraft
	inputs.property("minecraft", minecraftVersion)
	filesMatching("fabric.mod.json") {
		expand("version" to version, "minecraft" to minecraftVersion)
	}
}

tasks.withType<JavaCompile>().configureEach {
	options.encoding = "UTF-8"
	options.release = 25
}

java {
	sourceCompatibility = JavaVersion.VERSION_25
	targetCompatibility = JavaVersion.VERSION_25
}
