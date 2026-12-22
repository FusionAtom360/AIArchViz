// SPDX-License-Identifier: MIT
// Path C (spec 12.1): the mesh components hold the GLB's own triangles.
// Nothing is derived from profiles or parameters. Collision is not made from
// these meshes (12.1).

#include "ArchVizLoadCommon.h"
#include "ArchVizModel.h"
#include "ArchVizRuntime.h"
#include "Components/StaticMeshComponent.h"
#include "Engine/StaticMesh.h"
#include "GameFramework/Actor.h"
#include "StaticMeshResources.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"
#include "ProceduralMeshComponent.h"

namespace ArchViz
{
	namespace
	{
		/** One section with a vertex per triangle corner, so faces shade flat. */
		void FillSection(UProceduralMeshComponent& Component, const FMesh& Mesh)
		{
			TArray<FVector> Positions, Normals;
			TArray<int32> Triangles;
			for (int32 I = 0; I + 2 < Mesh.Indices.Num(); I += 3)
			{
				const FVector A = Mesh.Positions[Mesh.Indices[I]];
				const FVector B = Mesh.Positions[Mesh.Indices[I + 1]];
				const FVector C = Mesh.Positions[Mesh.Indices[I + 2]];
				// UE's front faces have the right-hand normal pointing inward.
				const FVector Normal = -FVector::CrossProduct(B - A, C - A).GetSafeNormal();
				for (const FVector& Corner : { A, B, C })
				{
					Triangles.Add(Positions.Add(Corner));
					Normals.Add(Normal);
				}
			}
			Component.CreateMeshSection_LinearColor(0, Positions, Triangles, Normals,
				TArray<FVector2D>(), TArray<FLinearColor>(), TArray<FProcMeshTangent>(), false);
		}

		/**
		 * Shows each section whose slot the element gives a material in that
		 * material (T-557). Glass sections cast no shadow, so sun and sky
		 * light come through; the file's other users name the same slots.
		 */
		void ApplySlots(UStaticMeshComponent& Component, const FElement& Element, const FModelSet::FEntry& Entry,
			const FMaterialSet& Materials)
		{
			FStaticMeshRenderData* Data = Entry.Mesh->GetRenderData();
			for (int32 S = 0; S < Entry.Model.Sections.Num(); ++S)
			{
				const FString* Id =
					Element.MaterialSlots.Find(Entry.Model.Materials[Entry.Model.Sections[S].Material].Name);
				if (Id && Materials.ApplyAt(Component, S, *Id) && Materials.IsGlass(*Id) && Data &&
					Data->LODResources.Num() > 0 && Data->LODResources[0].Sections.IsValidIndex(S))
				{
					Data->LODResources[0].Sections[S].bCastShadow = false;
					Component.MarkRenderStateDirty();
				}
			}
		}

		/** A model file's element: a static mesh component sharing the file's mesh, turned in quarter turns. */
		void PlaceModel(AActor& Actor, const FElement& Element, const FModelSet& Models, FLoadResult& Out)
		{
			UStaticMeshComponent* Component = NewObject<UStaticMeshComponent>(&Actor);
			Attach(Actor, *Component, Element.Translation);
			// Counterclockwise from above in the document; UE's yaw turns the other way.
			Component->SetWorldRotation(FRotator(0, -90.0 * Element.Rotation, 0));
			// The footprints in scene.json are the collision (spec 12.1).
			Component->SetCollisionEnabled(ECollisionEnabled::NoCollision);
			const FModelSet::FEntry& Entry = *Models.Find(Element.Mesh);
			FModelSet::Show(*Component, Entry);
			ApplySlots(*Component, Element, Entry, *Out.Materials);
			Out.Elements.Add(Element.Id, Component);
		}

		class FBufferLoader final : public ISceneLoader
		{
		public:
			virtual bool Load(const FString& PackageDir, AActor& Owner, FLoadResult& Out, FString& Error) override
			{
				FScene Scene;
				if (!ReadScene(PackageDir, Scene, Error))
				{
					return false;
				}
				// Read every mesh first, so a bad package makes no components.
				TArray<FMesh> Meshes;
				Meshes.SetNum(Scene.Elements.Num());
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FString& Name = Scene.Elements[I].Mesh;
					// A model file is read whole by the model set.
					if (Name.IsEmpty() || Scene.Elements[I].Rotation >= 0)
					{
						continue;
					}
					TArray<uint8> Bytes;
					if (!FFileHelper::LoadFileToArray(Bytes, *(PackageDir / Name)))
					{
						Error = FString::Printf(TEXT("cannot read %s"), *Name);
						return false;
					}
					if (!ReadGlb(Bytes, Meshes[I], Error))
					{
						Error = FString::Printf(TEXT("%s: %s"), *Name, *Error);
						return false;
					}
				}

				if (!FModelSet::Load(PackageDir, Scene, Out.Models, Error))
				{
					return false;
				}
				Out.Materials = FMaterialSet::Load(PackageDir, Scene);
				PlaceFiducials(Owner, Scene, Out);
				for (int32 I = 0; I < Scene.Elements.Num(); ++I)
				{
					const FElement& Element = Scene.Elements[I];
					AActor* Actor = SpawnElementActor(Owner, Element);
					Out.Actors.Add(Element.Id, Actor);
					if (Element.Mesh.IsEmpty())
					{
						continue;
					}
					if (Element.Rotation >= 0)
					{
						PlaceModel(*Actor, Element, *Out.Models, Out);
						continue;
					}
					UProceduralMeshComponent* Component = NewObject<UProceduralMeshComponent>(Actor);
					Attach(*Actor, *Component, Element.Translation);
					FillSection(*Component, Meshes[I]);
					Out.Elements.Add(Element.Id, Component);

					// A mesh has no slot per face yet: it takes the color of
					// its first slot by name.
					TArray<FString> Slots;
					Element.MaterialSlots.GetKeys(Slots);
					Slots.Sort();
					if (!Out.Materials->Apply(*Component,
							Slots.IsEmpty() ? FString() : Element.MaterialSlots[Slots[0]]))
					{
						Error = TEXT("the master material is missing from this build");
						return false;
					}
				}
				AddCollision(Owner, Scene, Out.Solids, Out.Actors);
				AddLights(Owner, Scene, Out.Lights, Out.Actors);
				StopFixtureShadows(Scene, Out.Elements);
				if (!MakeGlows(Scene, *Out.Models, Out.Elements, Out.Glows))
				{
					Error = TEXT("the emissive material is missing from this build");
					return false;
				}
				Out.Proposed = ProposedList(Scene);
				Out.Proposed.Append(Out.Materials->Notes());
				Out.Scene = MoveTemp(Scene);
				return true;
			}
		};
	}

	TUniquePtr<ISceneLoader> MakeBufferLoader()
	{
		return MakeUnique<FBufferLoader>();
	}
}
