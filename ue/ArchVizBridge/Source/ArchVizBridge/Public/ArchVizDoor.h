// SPDX-License-Identifier: MIT
// A door that opens (spec 12.3; T-626). scene.json gives its leaves and the
// way they move; this plays that back and derives no geometry (12.1).

#pragma once

#include "CoreMinimal.h"

class AActor;
class FJsonObject;
class UBoxComponent;
class UStaticMeshComponent;
class UWorld;

namespace ArchViz
{
	struct FElement;
	struct FLoadResult;

	/** How long a door takes to open or to close. */
	constexpr float DoorSeconds = 1;

	enum class EDoorMotion : uint8
	{
		Swing,
		Slide,
		Overhead
	};

	/** One moving piece of a door, in its element's frame and UE centimeters. */
	struct FDoorLeafFile
	{
		FString Mesh;
		/** Its collision while closed; it moves with the leaf. */
		FBox Closed = FBox(ForceInit);
	};

	/** The `door` of an element, in its element's frame and UE centimeters. */
	struct FDoor
	{
		EDoorMotion Motion = EDoorMotion::Swing;
		/** A swing's upright axis, and the yaw of the open leaf in degrees. */
		FVector Pivot = FVector::ZeroVector;
		double Yaw = 0;
		/** A slide's whole way. */
		FVector By = FVector::ZeroVector;
		/** The way an overhead door goes back, along local y: 1 or -1. */
		double Toward = 1;
		/**
		 * Where its track starts to bend, the head or with little headroom
		 * below it, and the radius of the bend.
		 */
		double Top = 0;
		double Radius = 0;
		TArray<FDoorLeafFile> Leaves;
	};

	/** Reads an element's `door`; false when it is malformed. */
	bool ParseDoor(const FJsonObject& Object, FDoor& Out);

	/**
	 * Where leaf `Closed` of `Door` is when it is `Open` of the way, 0 closed
	 * to 1 open: a transform in the element's frame.
	 */
	ARCHVIZBRIDGE_API FTransform LeafPose(const FDoor& Door, const FBox& Closed, double Open);

	/** A door as it stands in the world. It is closed after a load. */
	struct FPlacedDoor
	{
		FDoor Door;
		FTransform Frame;
		/** One per leaf of `Door`: its mesh, with its collision box on it. */
		TArray<UStaticMeshComponent*> Meshes;
		TArray<UBoxComponent*> Boxes;
		/** What E last asked for, and how far the leaves are. */
		bool bOpen = false;
		double At = 0;
	};

	/** Makes the leaves of an element with a door, on its actor. */
	void PlaceDoor(AActor& Actor, const FElement& Element, FLoadResult& Out);

	/**
	 * Moves a door `Seconds` on toward what was last asked for. It waits while
	 * the next step would put a leaf into a player.
	 */
	void MoveDoor(UWorld& World, FPlacedDoor& Door, float Seconds);
}
