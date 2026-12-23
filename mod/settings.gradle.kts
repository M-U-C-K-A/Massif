pluginManagement {
	repositories {
		maven("https://maven.fabricmc.net/") { name = "Fabric" }
		mavenCentral()
		gradlePluginPortal()
	}
}

plugins {
	id("net.fabricmc.fabric-loom") version "1.19.7" apply false
	id("org.gradle.toolchains.foojay-resolver-convention") version "1.0.0"
}

rootProject.name = "massif"

// One project per Minecraft version, all built from src/main and from what differs in src/<version>.
for (minecraft in listOf("26.3", "26.4")) {
	include("$minecraft-fabric")
	project(":$minecraft-fabric").apply {
		projectDir = file("versions/$minecraft-fabric")
		buildFileName = "../../fabric.gradle.kts"
	}
}
